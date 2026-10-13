// Doors, windows and cased openings set into walls: the 'opening' entity
// (slide along / hop between walls, flip, properties), the Door and Window
// tools, the core opening styles (hinged door, double-hung window, cased
// opening), the plan drawer and the 3D builder.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Build3DContext, MeshMeta, OpeningFrame, OpeningStyle, PropSection } from '../../core/registry';
import { add, closestOnSegment, cross, dot, perp, scale, sub, teePoints, type Vec2 } from '../../core/geometry';
import { clampOpening, clone, deleteOpening, newId, pointOnWall, registerNormalizer, wallDir, type Opening, type OpeningKind, type PlanData, type Wall } from '../../core/model';
import {
  openingStyles,
  wallKindOf,
  registerBuilder3D,
  registerCommand,
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerOpeningStyle,
  registerProps,
  registerTool,
  registerToolGroup,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { DrawingBuilder } from '../../core/drawing';
import { openingSpan, roundAlong, spanTop, teeSpan, wallSpans, wallTees, type WallSpan } from './tees';

export { levelTees, openingSpan, spanTop, teeSpan, wallSpans, wallTees, type WallSpan } from './tees';

registerLayer({ id: 'doors', name: 'Doors', group: 'Architectural', order: 40, has3d: true });
registerLayer({ id: 'windows', name: 'Windows', group: 'Architectural', order: 41, has3d: true });
registerToolGroup({ id: 'doors', label: 'Doors', order: 20 });
registerToolGroup({ id: 'windows', label: 'Windows', order: 30 });

const DEFAULT_STYLE: Record<OpeningKind, string> = { door: 'hinged', window: 'double-hung', opening: 'cased-opening' };
const DOOR_COLOR = '#8a6a45';
const WINDOW_FILL = '#7cc4e8';
const LINE = '#1e1d1b';

const findOpening = (d: PlanData, id: string): Opening | undefined => d.openings.find((o) => o.id === id);

/** The registered style for an opening (falls back to its kind's default). */
export function styleOf(o: Opening): OpeningStyle | undefined {
  const s = o.style ? openingStyles.get(o.style) : undefined;
  if (s && s.kind === o.kind) return s;
  return openingStyles.get(DEFAULT_STYLE[o.kind]) ?? openingStyles.all().find((x) => x.kind === o.kind);
}

export function openingFrame(app: App, o: Opening): OpeningFrame | null {
  const wall = app.store.wall(o.wallId);
  if (!wall) return null;
  const u = wallDir(wall);
  const n = perp(u);
  const s0 = o.offset - o.width / 2;
  const s1 = o.offset + o.width / 2;
  return { wall, u, n, s0, s1, c0: pointOnWall(wall, s0), c1: pointOnWall(wall, s1), floorY: app.store.elevation(wall.levelId) };
}

function layerOf(o: Opening): string {
  return o.kind === 'window' ? 'windows' : 'doors';
}

/** Can a wall host openings? (Not kinds registered with hostsOpenings: false, e.g. dividers, railings.) */
export function hostsOpenings(w: Wall): boolean {
  return wallKindOf(w).hostsOpenings !== false;
}

/** Minimum clear distance between two openings in the same wall. */
const OPENING_GAP = 2;

/**
 * The center offset nearest `want` where an opening of `width` fits on wall
 * `w` inside the wall's end margins without overlapping the wall's other
 * openings (keeping OPENING_GAP between them). Null when there is no room.
 * With `span` (tees.ts: the stretch between the T-junctions around the
 * opening), only within that stretch, its ends kept clear like a wall's.
 */
export function freeOffset(w: Wall, openings: Opening[], width: number, want: number, exceptId?: string, span?: WallSpan): number | null {
  const { s0, s1 } = span ?? teeSpan(w, [], want);
  const margin = Math.min(w.thickness / 2 + 1, (s1 - s0) / 4);
  const lo = s0 + margin + width / 2;
  const hi = s1 - margin - width / 2;
  if (hi < lo - 1e-6) return null;
  let free: [number, number][] = [[lo, Math.max(lo, hi)]];
  for (const o of openings) {
    if (o.wallId !== w.id || o.id === exceptId || (span && (o.offset < s0 || o.offset > s1))) continue;
    const a = o.offset - (o.width + width) / 2 - OPENING_GAP;
    const b = o.offset + (o.width + width) / 2 + OPENING_GAP;
    free = free.flatMap(([s, e]): [number, number][] => {
      if (b <= s || a >= e) return [[s, e]];
      const out: [number, number][] = [];
      if (a > s) out.push([s, a]);
      if (b < e) out.push([b, e]);
      return out;
    });
  }
  let best: number | null = null;
  for (const [s, e] of free) {
    const c = Math.max(s, Math.min(e, want));
    if (best === null || Math.abs(c - want) < Math.abs(best - want)) best = c;
  }
  return best;
}

/** Painted overrides of an entity, keyed by slot. */
function overridesOf(d: PlanData, id: string): Record<string, string> {
  const prefix = `${id}:`;
  const out: Record<string, string> = {};
  for (const [k, m] of Object.entries(d.materials)) if (k.startsWith(prefix)) out[k.slice(prefix.length)] = m;
  return out;
}

/** A wall and the stretch of it a door or window keeps to (the whole wall, or the part between T-junctions). */
interface Piece {
  wall: Wall;
  span: WallSpan;
}

/**
 * Nearest opening-capable wall stretch on a level within maxD (plus half its
 * thickness) of p. Beyond a corner, where both walls are as near, the one
 * whose line p is nearer to (not the one stored first).
 */
function nearestPiece(walls: readonly Wall[], levelId: string, p: Vec2, maxD: number): (Piece & { point: Vec2; d: number }) | null {
  let best: (Piece & { point: Vec2; d: number; line: number }) | null = null;
  for (const w of walls) {
    if (w.levelId !== levelId || !hostsOpenings(w)) continue;
    const limit = maxD + w.thickness / 2;
    if (closestOnSegment(p, w.a, w.b).d >= limit) continue;
    const line = Math.abs(cross(wallDir(w), sub(p, w.a)));
    for (const span of wallSpans(w, wallTees(walls, w))) {
      const c = closestOnSegment(p, pointOnWall(w, span.s0), pointOnWall(w, span.s1));
      if (c.d >= limit || (best && (c.d > best.d + 1e-6 || (c.d > best.d - 1e-6 && line > best.line - 1e-6)))) continue;
      best = { wall: w, span, point: c.point, d: c.d, line };
    }
  }
  return best;
}

/** Is the wall (or its stretch `span`) long enough for an opening this wide? */
function fits(w: Wall, width: number, span: WallSpan = teeSpan(w, [], 0)): boolean {
  return span.s1 - span.s0 >= width + w.thickness + 2;
}

/** Where along wall w the cursor at p is, in whole inches from the stretch's start. */
const alongAt = (w: Wall, span: WallSpan, p: Vec2): number => roundAlong(span, dot(sub(p, w.a), wallDir(w)));

// A wall ending on a door's or window's wall (drawn or moved there) pushes the
// opening off the T into the stretch its centre is in, narrowing it to fit,
// as splitting the wall there does; one left 1" wide or less goes, as in core.
registerNormalizer((d) => {
  const walls = new Map(d.walls.map((w) => [w.id, w]));
  const levels = new Map<string, Map<string, Vec2[]>>();
  let narrowed = false;
  for (const o of d.openings) {
    const w = walls.get(o.wallId);
    if (!w) continue;
    let tees = levels.get(w.levelId);
    if (!tees) levels.set(w.levelId, (tees = teePoints(d.walls.filter((x) => x.levelId === w.levelId))));
    const pts = tees.get(w.id);
    if (!pts) continue;
    const u = wallDir(w);
    clampOpening(w, o, teeSpan(w, pts.map((p) => dot(sub(p, w.a), u)), o.offset));
    if (o.width <= 1) narrowed = true;
  }
  if (narrowed) d.openings = d.openings.filter((o) => o.width > 1);
});

// ---------------------------------------------------------------------------
// Entity type

registerEntityType({
  id: 'opening',
  title: (app, id) => {
    const o = app.store.opening(id);
    if (!o) return 'Opening';
    return placementHooks.title?.(o) ?? styleOf(o)?.label ?? (o.kind === 'door' ? 'Door' : o.kind === 'window' ? 'Window' : 'Opening');
  },
  exists: (app, id) => !!app.store.opening(id),
  levelOf: (app, id) => app.store.levelIdOf(id),
  remove: (d, id) => deleteOpening(d, id),
  translate(d, id, delta, moving) {
    const o = findOpening(d, id);
    if (!o) return;
    if (moving.some((r) => r.type === 'wall' && r.id === o.wallId)) return;
    const w = d.walls.find((x) => x.id === o.wallId);
    if (!w) return;
    const span = openingSpan(d.walls, w, o.offset);
    o.offset += dot(delta, wallDir(w));
    clampOpening(w, o, span);
  },
  copy(app, id, selection) {
    const o = app.store.opening(id);
    const w = o && app.store.wall(o.wallId);
    if (!o || !w) return null;
    // A copied wall carries its openings; don't paste them a second time.
    if (selection?.some((r) => r.type === 'wall' && r.id === o.wallId)) return null;
    return { opening: clone(o), at: pointOnWall(w, o.offset), materials: overridesOf(app.store.data, id) };
  },
  paste(d, data, levelId, delta) {
    const src = data as { opening: Opening; at: Vec2; materials?: Record<string, string> };
    if (!src?.opening) return null;
    const best = nearestPiece(d.walls, levelId, add(src.at, delta), 24);
    if (!best || !fits(best.wall, src.opening.width, best.span)) return null;
    const offset = freeOffset(best.wall, d.openings, src.opening.width, dot(sub(best.point, best.wall.a), wallDir(best.wall)), undefined, best.span);
    if (offset === null) return null;
    const o: Opening = { ...clone(src.opening), id: newId('o'), wallId: best.wall.id, offset };
    clampOpening(best.wall, o, best.span);
    d.openings.push(o);
    for (const [slot, m] of Object.entries(src.materials ?? {})) d.materials[`${o.id}:${slot}`] = m;
    return o.id;
  },
  drag(app, id) {
    const o0 = app.store.opening(id);
    const w0 = o0 && app.store.wall(o0.wallId);
    if (!o0 || !w0) return null;
    const levelId = w0.levelId;
    return {
      move(p) {
        const d = app.store.data;
        const o = findOpening(d, id);
        if (!o) return;
        let w = d.walls.find((x) => x.id === o.wallId)!;
        let span = openingSpan(d.walls, w, o.offset);
        // Hop to another wall, or past a T-junction along this one, when the cursor is clearly nearer to it (and there is room).
        const near = nearestPiece(d.walls, levelId, p, 12);
        if (near && (near.wall.id !== w.id || near.span.s0 !== span.s0) && fits(near.wall, o.width, near.span)) {
          const cur = closestOnSegment(p, pointOnWall(w, span.s0), pointOnWall(w, span.s1)).d;
          const there = freeOffset(near.wall, d.openings, o.width, alongAt(near.wall, near.span, p), o.id, near.span);
          if (near.d + 2 < cur && there !== null) {
            o.wallId = near.wall.id;
            w = near.wall;
            span = near.span;
          }
        }
        // Slide along the wall, stopping short of other doors and windows and of T-junctions.
        const at = freeOffset(w, d.openings, o.width, alongAt(w, span, p), o.id, span);
        if (at !== null) o.offset = at;
        clampOpening(w, o, span);
      },
    };
  },
  overlay(app, id, d) {
    const o = app.store.opening(id);
    const f = o && openingFrame(app, o);
    if (!o || !f) return;
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const off = f.wall.thickness / 2 + 16 * px;
    const a = add(f.c0, scale(f.n, -off));
    const b = add(f.c1, scale(f.n, -off));
    d.line(a, b, { color: '#2f7de1' });
    for (const s of [a, b]) d.line(add(s, scale(f.n, -4 * px)), add(s, scale(f.n, 4 * px)), { color: '#2f7de1' });
    const label = o.kind === 'door' ? formatLength(o.width) : `${formatLength(o.width)} × ${formatLength(o.height)}`;
    d.text(scale(add(a, b), 0.5), label, { px: 11, bold: true, color: '#2f7de1', bg: 'rgba(255,255,255,0.92)' });
  },
});

function flipDoor(app: App, swing: boolean): void {
  const ids = app.selection.filter((r) => r.type === 'opening').map((r) => r.id);
  app.store.commit((d) => {
    for (const id of ids) {
      const o = findOpening(d, id);
      if (!o || o.kind !== 'door') continue;
      if (swing) o.swingRight = !o.swingRight;
      else o.hingeAtB = !o.hingeAtB;
    }
  });
}

const doorSelected = (app: App): boolean => app.selection.some((r) => r.type === 'opening' && app.store.opening(r.id)?.kind === 'door');

registerCommand({ id: 'openings.flipHinge', label: 'Flip Door Hinge Side', menu: 'Openings', order: 50, key: 'F', separator: true, enabled: doorSelected, run: (app) => flipDoor(app, false) });
registerCommand({ id: 'openings.flipSwing', label: 'Flip Door Swing', menu: 'Openings', order: 51, key: 'Shift+F', enabled: doorSelected, run: (app) => flipDoor(app, true) });

// ---------------------------------------------------------------------------
// Properties

function styleOptions(kind: OpeningKind): { value: string; label: string }[] {
  const kinds: OpeningKind[] = kind === 'window' ? ['window'] : ['door', 'opening'];
  return openingStyles
    .all()
    .filter((s) => kinds.includes(s.kind))
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || a.label.localeCompare(b.label))
    .map((s) => ({ value: s.id, label: s.label }));
}

registerProps({
  id: 'opening',
  type: 'opening',
  order: 0,
  sections(app, ref) {
    const o = app.store.opening(ref.id);
    if (!o) return null;
    const style = styleOf(o);
    const overlap = new Error('overlap');
    const edit = (fn: (x: Opening) => void): void => {
      try {
        app.store.commit((d) => {
          const x = findOpening(d, o.id);
          const w = x && d.walls.find((ww) => ww.id === x.wallId);
          if (!x || !w) return;
          const span = openingSpan(d.walls, w, x.offset);
          fn(x);
          clampOpening(w, x, span);
          // A wider opening may shift along the wall, but never over another one or past a T-junction.
          const at = freeOffset(w, d.openings, x.width, x.offset, x.id, span);
          if (at === null) throw overlap;
          x.offset = at;
        });
      } catch (err) {
        if (err !== overlap) throw err;
        app.ui.toast("There isn't room for that in this wall without overlapping another door or window.", 'error');
        app.ui.refreshPanels();
      }
    };
    const fields: PropSection['fields'] = [
      {
        kind: 'select',
        label: 'Style',
        value: style?.id ?? '',
        options: styleOptions(o.kind),
        set: (id) =>
          edit((x) => {
            const s = openingStyles.get(id);
            if (!s) return;
            x.style = id;
            x.kind = s.kind;
            if (s.kind === 'door') x.sill = 0;
          }),
      },
      { kind: 'length', label: 'Width', value: o.width, min: 6, set: (v) => edit((x) => (x.width = v)) },
      { kind: 'length', label: 'Height', value: o.height, min: 6, set: (v) => edit((x) => (x.height = v)) },
    ];
    if (o.kind !== 'door') fields.push({ kind: 'length', label: 'Sill height', value: o.sill, min: 0, set: (v) => edit((x) => (x.sill = v)) });
    if (o.kind === 'door') {
      fields.push(
        { kind: 'button', label: 'Change Opening/Hinge Side', run: () => flipDoor(app, false) },
        { kind: 'button', label: 'Change Swing Side', run: () => flipDoor(app, true) },
      );
    }
    fields.push({ kind: 'button', label: `Delete ${(style?.label ?? 'opening').toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
    return { title: style?.label ?? 'Opening', order: 0, fields };
  },
});

// ---------------------------------------------------------------------------
// Plan drawer

registerDrawer({
  id: 'openings',
  order: 40,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const o of app.store.openingsOn(level.id)) {
      const f = openingFrame(app, o);
      if (!f || !hostsOpenings(f.wall)) continue;
      const style = styleOf(o);
      d.with({ layer: layerOf(o), ref: { type: 'opening', id: o.id }, pick: 3 }, () => {
        // An invisible hit area spanning the wall gap.
        const h = f.wall.thickness / 2 + 0.5;
        d.polygon([add(f.c0, scale(f.n, h)), add(f.c1, scale(f.n, h)), sub(f.c1, scale(f.n, h)), sub(f.c0, scale(f.n, h))], { fill: 'transparent' });
        try {
          style?.draw2d(app, d, o, f, opts);
        } catch (err) {
          console.error(`Opening style ${style?.id} failed to draw`, err);
        }
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D builder

registerBuilder3D({
  id: 'openings',
  order: 12,
  build(ctx) {
    const app = ctx.app;
    for (const o of ctx.plan.openings) {
      const f = openingFrame(app, o);
      if (!f || !hostsOpenings(f.wall)) continue;
      const style = styleOf(o);
      if (!style) continue;
      try {
        style.build3d(ctx, o, f);
      } catch (err) {
        console.error(`Opening style ${style.id} failed to build`, err);
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Shared 3D helpers for styles

/** Helpers for building opening parts in the wall's frame (s along the wall, t across it). */
export function openingKit(ctx: Build3DContext, o: Opening, f: OpeningFrame) {
  const meta = (extra: Partial<MeshMeta> = {}): MeshMeta => ({ layer: layerOf(o), ref: { type: 'opening', id: o.id }, levelId: f.wall.levelId, ...extra });
  const rotY = Math.atan2(-f.u.y, f.u.x);
  /** A box centered at (s, t) in the wall frame, `len` along the wall, `depth` across, between absolute heights y0..y1. */
  const box = (s: number, t: number, len: number, depth: number, y0: number, y1: number, mat: THREE.Material, extra: Partial<MeshMeta> = {}): THREE.Mesh | null => {
    if (len <= 0.01 || depth <= 0.01 || y1 - y0 <= 0.01) return null;
    const c = add(add(f.wall.a, scale(f.u, s)), scale(f.n, t));
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(len, y1 - y0, depth), mat);
    mesh.position.set(c.x, (y0 + y1) / 2, c.y);
    mesh.rotation.y = rotY;
    ctx.add(mesh, meta(extra));
    return mesh;
  };
  return { meta, box, rotY };
}

/** Jambs and head lining the cut faces of the wall (shared by every style). */
function liningAndCasing(ctx: Build3DContext, o: Opening, f: OpeningFrame, casing: boolean): void {
  const { box } = openingKit(ctx, o, f);
  const trim = ctx.mat(`${o.id}:trim`, 'trim-white');
  const jamb = 0.75;
  const depth = f.wall.thickness + 1;
  const y0 = f.floorY + o.sill;
  const top = y0 + o.height;
  box(f.s0 + jamb / 2, 0, jamb, depth, y0, top, trim, { surface: `${o.id}:trim` });
  box(f.s1 - jamb / 2, 0, jamb, depth, y0, top, trim, { surface: `${o.id}:trim` });
  box((f.s0 + f.s1) / 2, 0, o.width, depth, top - jamb, top, trim, { surface: `${o.id}:trim` });
  if (casing) {
    // Flat casing around the opening on both faces.
    const cw = 3.5;
    const ct = 0.75;
    for (const side of [1, -1]) {
      const t = side * (f.wall.thickness / 2 + ct / 2);
      box(f.s0 - cw / 2, t, cw, ct, y0, top + cw, trim, { surface: `${o.id}:trim` });
      box(f.s1 + cw / 2, t, cw, ct, y0, top + cw, trim, { surface: `${o.id}:trim` });
      box((f.s0 + f.s1) / 2, t, o.width + cw * 2, ct, top, top + cw, trim, { surface: `${o.id}:trim` });
    }
  }
}

// ---------------------------------------------------------------------------
// Styles

function drawDoorSwing(d: DrawingBuilder, o: Opening, f: OpeningFrame, color: string): void {
  const h = f.wall.thickness / 2;
  const hinge = o.hingeAtB ? f.c1 : f.c0;
  const free = o.hingeAtB ? f.c0 : f.c1;
  const side = o.swingRight ? -1 : 1;
  const face = add(hinge, scale(f.n, side * h));
  const leafEnd = add(face, scale(f.n, side * o.width));
  d.line(face, leafEnd, { color, width: 1.5 });
  const start = Math.atan2(leafEnd.y - face.y, leafEnd.x - face.x);
  const freeFace = add(free, scale(f.n, side * h));
  const end = Math.atan2(freeFace.y - face.y, freeFace.x - face.x);
  let delta = end - start;
  while (delta > Math.PI) delta -= Math.PI * 2;
  while (delta < -Math.PI) delta += Math.PI * 2;
  d.arc(face, o.width, start, start + delta, { stroke: { color, width: 0.75, dash: [4, 3] }, ccw: delta > 0 });
}

function jambLines(d: DrawingBuilder, f: OpeningFrame): void {
  const h = f.wall.thickness / 2;
  for (const c of [f.c0, f.c1]) d.line(add(c, scale(f.n, h)), sub(c, scale(f.n, h)), { color: LINE, width: 1 });
}

registerOpeningStyle({
  id: 'hinged',
  kind: 'door',
  label: 'Hinged Door',
  category: 'Doors/Interior',
  order: 0,
  defaults: { width: 36, height: 80, sill: 0 },
  draw2d(_app, d, o, f) {
    jambLines(d, f);
    drawDoorSwing(d, o, f, DOOR_COLOR);
  },
  build3d(ctx, o, f) {
    liningAndCasing(ctx, o, f, true);
    const { meta } = openingKit(ctx, o, f);
    const jamb = 0.75;
    const h = f.wall.thickness / 2;
    // Door leaf, open 90 degrees, hinged at one jamb and swung to one side.
    const side = o.swingRight ? -1 : 1;
    const hingeS = o.hingeAtB ? f.s1 - jamb : f.s0 + jamb;
    const leafW = o.width - 2 * jamb;
    const leafT = 1.75;
    const inward = o.hingeAtB ? -1 : 1;
    const hinge = add(add(f.wall.a, scale(f.u, hingeS + (inward * leafT) / 2)), scale(f.n, side * h));
    const center = add(hinge, scale(f.n, (side * leafW) / 2));
    const leafH = o.height - jamb - 0.5;
    const leaf = new THREE.Mesh(new THREE.BoxGeometry(leafW, leafH, leafT), ctx.mat(`${o.id}:leaf`, 'door-wood'));
    leaf.position.set(center.x, f.floorY + o.sill + leafH / 2, center.y);
    const dir = scale(f.n, side);
    leaf.rotation.y = Math.atan2(-dir.y, dir.x);
    ctx.add(leaf, meta({ surface: `${o.id}:leaf` }));
    const knobPos = add(hinge, scale(f.n, side * (leafW - 3)));
    for (const off of [-1, 1]) {
      const k = new THREE.Mesh(new THREE.SphereGeometry(1.1, 12, 8), ctx.mat(`${o.id}:hardware`, 'metal-brushed'));
      const p = add(knobPos, scale(f.u, off * inward * 1.6));
      k.position.set(p.x, f.floorY + o.sill + 36, p.y);
      ctx.add(k, meta({ surface: `${o.id}:hardware` }));
    }
  },
});

registerOpeningStyle({
  id: 'double-hung',
  kind: 'window',
  label: 'Double-Hung Window',
  category: 'Windows',
  order: 0,
  defaults: { width: 36, height: 48, sill: 32 },
  draw2d(_app, d, _o, f) {
    const h = f.wall.thickness / 2;
    const q = [add(f.c0, scale(f.n, h)), add(f.c1, scale(f.n, h)), sub(f.c1, scale(f.n, h)), sub(f.c0, scale(f.n, h))];
    d.polygon(q, { fill: WINDOW_FILL, stroke: { color: LINE, width: 0.75 } });
    d.line(f.c0, f.c1, { color: LINE, width: 0.75 });
  },
  build3d(ctx, o, f) {
    const { box } = openingKit(ctx, o, f);
    const trim = ctx.mat(`${o.id}:trim`, 'trim-white');
    const frame = ctx.mat(`${o.id}:frame`, 'window-frame-white');
    const glass = ctx.mat(`${o.id}:glass`, 'glass-clear');
    liningAndCasing(ctx, o, f, true);
    const jamb = 0.75;
    const depth = f.wall.thickness + 1;
    const y0 = f.floorY + o.sill;
    const top = y0 + o.height;
    const mid = (f.s0 + f.s1) / 2;
    box(mid, 0, o.width + 4, depth + 2, y0, y0 + 1, trim, { surface: `${o.id}:trim` }); // sill board
    const fw = 2;
    const ft = 2;
    const inner = o.width - 2 * jamb;
    box(mid, 0, inner, ft, y0 + 1, y0 + 1 + fw, frame, { surface: `${o.id}:frame` });
    box(mid, 0, inner, ft, top - jamb - fw, top - jamb, frame, { surface: `${o.id}:frame` });
    box(f.s0 + jamb + fw / 2, 0, fw, ft, y0 + 1, top - jamb, frame, { surface: `${o.id}:frame` });
    box(f.s1 - jamb - fw / 2, 0, fw, ft, y0 + 1, top - jamb, frame, { surface: `${o.id}:frame` });
    // Meeting rail between the two sashes.
    const railY = y0 + 1 + (o.height - jamb - 1) / 2;
    box(mid, 0.6, inner, ft + 1.2, railY - 1, railY + 1, frame, { surface: `${o.id}:frame` });
    if (o.width >= 48) box(mid, 0, fw, ft, y0 + 1, top - jamb, frame, { surface: `${o.id}:frame` });
    box(mid, 0, inner, 0.25, y0 + 1, top - jamb, glass, { shadows: false, surface: `${o.id}:glass` });
  },
});

registerOpeningStyle({
  id: 'cased-opening',
  kind: 'opening',
  label: 'Cased Opening',
  category: 'Doors/Openings',
  order: 50,
  defaults: { width: 36, height: 80, sill: 0 },
  draw2d(_app, d, _o, f) {
    jambLines(d, f);
  },
  build3d(ctx, o, f) {
    liningAndCasing(ctx, o, f, true);
  },
});

// ---------------------------------------------------------------------------
// Door / Window placement tools
//
// Chief Architect [M p.572-574, p.604]: every Build > Door / Window tool
// places its own type from that type's defaults (the Door tool never
// "remembers" a style picked from the library); the door swings toward the
// side of the wall you click nearest, and holding the button while moving
// toward a jamb chooses the hinge (or opening) side. A library door clicked
// on a doorway fills it; clicking an existing door or window with a door or
// window tool selects it, and a double-click opens its specification.
// Library and menu presets place through the hidden 'place-opening' tool, so
// the Build tools keep their own type.

/** What a click would place: the plan hook (door-window-library) applies the type defaults. */
export interface PlacementRequest {
  toolId: string;
  /** A style chosen for this placement (library / menu preset), or null for the tool's own type. */
  style: string | null;
  /** The style names a door / window type (Build > Door > Pocket Door): place that type from its defaults. */
  typeMode: boolean;
  wall: Wall;
  /** Distance of the cursor along the wall from end a. */
  offset: number;
  /** Side of the wall the cursor is on: +1 = the wall's left (+normal) side. */
  side: 1 | -1;
}

export interface PlacementPlan {
  style: string;
  kind: OpeningKind;
  width: number;
  height: number;
  sill: number;
  /** Extra fields for the new opening (e.g. interior / exterior). */
  extra?: Partial<Opening>;
  /** What is being placed, for the status bar and preview ("Exterior Door", "Pocket Door"...). */
  label: string;
}

/** Hooks the door & window library fills in (type defaults, defaults dialogs). */
export const placementHooks: {
  plan?: (app: App, req: PlacementRequest) => PlacementPlan | null;
  /** Open the defaults dialog that a tool uses (from its idle properties). */
  openDefaults?: (app: App, toolId: string, style: string | null) => void;
  /** An opening's name when its style's label doesn't fit (e.g. "Mulled Unit"). */
  title?: (o: Opening) => string | null;
} = {};

export interface PlacementToolSpec {
  id: string;
  label: string;
  /** Toolbar group; omit for a tool that is reached only through commands. */
  group?: 'doors' | 'windows';
  menu?: string;
  key?: string;
  order: number;
  icon?: string;
  description?: string;
  /** The style the tool places from its own button; null = chosen by startPlacingOpening (library). */
  style: string | null;
  /** 'door' or 'window' (for messages). */
  noun: string;
  /** Double-click on the tool's button: its defaults (Default Settings section ids or a command). */
  defaults?: string | string[];
}

interface Candidate {
  o: Opening;
  wall: Wall;
  /** The stretch of the wall the opening goes in (between the T-junctions around it). */
  span: WallSpan;
  plan: PlacementPlan;
  /** Fits on the wall without overlapping another opening. */
  ok: boolean;
  /** Fill / replace this existing opening (a library door on a doorway). */
  replace?: string;
  /** The cursor is on this existing opening: a click selects it. */
  select?: string;
}

interface PlaceState {
  spec: PlacementToolSpec;
  style: string | null;
  width: number | null;
  height: number | null;
  sill: number | null;
  /** Set by startPlacingOpening so the next activation keeps the chosen style. */
  keepStyle: boolean;
  /** The chosen style stands for its type (see PlacementRequest.typeMode). */
  typeMode: boolean;
  hover: Candidate | null;
  press: { c: Candidate; p0: Vec2; dragged: boolean } | null;
}

const placeStates = new Map<string, PlaceState>();

/** The tool placing library / menu presets. */
export const PLACE_OPENING_TOOL = 'place-opening';

/** The core plan: the style's own size, or the plan's door/window defaults for the kind's default style. */
function corePlan(app: App, req: PlacementRequest, st: PlaceState): PlacementPlan | null {
  const style = openingStyles.get(req.style ?? st.spec.style ?? DEFAULT_STYLE[st.spec.noun === 'window' ? 'window' : 'door']);
  if (!style) return null;
  const ps = app.store.data.settings;
  const own = style.id !== DEFAULT_STYLE[style.kind];
  const base = own ? style.defaults : style.kind === 'door' ? { ...ps.door, sill: 0 } : style.kind === 'window' ? ps.window : style.defaults;
  return { style: style.id, kind: style.kind, width: base.width, height: base.height, sill: style.kind === 'door' ? 0 : base.sill, label: style.label };
}

function planFor(app: App, st: PlaceState, req: PlacementRequest): PlacementPlan | null {
  if (placementHooks.plan) {
    try {
      const p = placementHooks.plan(app, req);
      if (p) return p;
    } catch (err) {
      console.error('Opening placement plan failed', err);
    }
  }
  return corePlan(app, req, st);
}

/** Is the cursor on an existing opening of this wall? */
function openingUnder(app: App, w: Wall, along: number, d: number): Opening | undefined {
  const tol = w.thickness / 2 + 6 / Math.max(app.editor.zoom, 0.05);
  if (d > tol) return undefined;
  return app.store.data.openings.find((x) => x.wallId === w.id && Math.abs(x.offset - along) <= x.width / 2);
}

/** What a click at p would do with this tool. */
export function placementCandidate(app: App, toolId: string, p: Vec2): Candidate | null {
  const st = placeStates.get(toolId);
  if (!st) return null;
  const hit = nearestPiece(app.store.data.walls, app.levelId, p, 24 / Math.max(app.editor.zoom, 0.05) + 6);
  if (!hit) return null;
  const { wall: w, span } = hit;
  const u = wallDir(w);
  const n = perp(u);
  const along = dot(sub(hit.point, w.a), u);
  const side: 1 | -1 = dot(sub(p, hit.point), n) < 0 ? -1 : 1;
  const plan = planFor(app, st, { toolId, style: st.style, typeMode: st.typeMode, wall: w, offset: along, side });
  if (!plan) return null;
  const width = st.width ?? plan.width;
  const height = st.height ?? plan.height;
  const sill = plan.kind === 'door' ? 0 : st.sill ?? plan.sill;
  const under = openingUnder(app, w, along, hit.d);
  if (under) {
    // Chief: a library door clicked on a doorway (or another door) goes into it.
    const fill = st.spec.style === null && plan.kind !== 'window' && under.kind !== 'window';
    if (!fill) return { o: under, wall: w, span, plan, ok: false, select: under.id };
    const o: Opening = { ...clone(under), ...(plan.extra ?? {}), kind: plan.kind, style: plan.style, sill: under.kind === 'window' ? 0 : under.sill };
    if (o.kind === 'door' && under.kind !== 'door') {
      if (side < 0) o.swingRight = true;
      else delete o.swingRight;
    }
    return { o, wall: w, span, plan, ok: true, replace: under.id };
  }
  const free = fits(w, width, span) ? freeOffset(w, app.store.data.openings, width, roundAlong(span, along), undefined, span) : null;
  const o: Opening = { ...(plan.extra ?? {}), id: 'preview', wallId: w.id, kind: plan.kind, style: plan.style, offset: free ?? along, width, height, sill };
  if (o.kind === 'door' && side < 0) o.swingRight = true;
  o.height = Math.max(6, Math.min(o.height, spanTop(w, span) - o.sill - 2));
  return { o, wall: w, span, plan, ok: free !== null };
}

/** Pressed and dragged: the hinge goes to the jamb the cursor moves toward, the swing to its side (Chief). */
export function dragHinge(o: Opening, w: Wall, p: Vec2): void {
  const u = wallDir(w);
  const along = dot(sub(p, w.a), u);
  if (Math.abs(along - o.offset) > Math.min(3, o.width / 6)) {
    if (along > o.offset) o.hingeAtB = true;
    else delete o.hingeAtB;
  }
  const across = dot(sub(p, pointOnWall(w, o.offset)), perp(u));
  if (o.kind === 'door' && Math.abs(across) > w.thickness / 2) {
    if (across < 0) o.swingRight = true;
    else delete o.swingRight;
  }
}

function frameOf(app: App, o: Opening, w: Wall): OpeningFrame {
  const u = wallDir(w);
  const s0 = o.offset - o.width / 2;
  const s1 = o.offset + o.width / 2;
  return { wall: w, u, n: perp(u), s0, s1, c0: pointOnWall(w, s0), c1: pointOnWall(w, s1), floorY: app.store.elevation(w.levelId) };
}

const PREVIEW = '#2f7de1';
const PREVIEW_BAD = '#c2412d';

/** The style's own plan symbol, recoloured as a preview. */
function drawPreviewSymbol(app: App, d: DrawingBuilder, o: Opening, f: OpeningFrame): void {
  const style = styleOf(o);
  if (!style) return;
  const sub2 = new DrawingBuilder('overlay');
  try {
    style.draw2d(app, sub2, o, f, { ghost: false, print: false, zoom: app.editor.zoom });
  } catch {
    return;
  }
  for (const p of sub2.prims) {
    if (p.k === 'text' || p.k === 'image') continue;
    p.layer = 'overlay';
    delete p.ref;
    if (p.stroke) p.stroke = { ...p.stroke, color: PREVIEW };
    if (p.fill && p.fill !== 'transparent') p.fill = 'rgba(234,242,253,0.9)';
    d.add(p);
  }
}

function outline(d: DrawingBuilder, f: OpeningFrame, ok: boolean, fill = true): void {
  const h = f.wall.thickness / 2 + 1;
  d.polygon([add(f.c0, scale(f.n, h)), add(f.c1, scale(f.n, h)), sub(f.c1, scale(f.n, h)), sub(f.c0, scale(f.n, h))], {
    fill: fill ? (ok ? 'rgba(47,125,225,0.16)' : 'rgba(194,65,45,0.25)') : undefined,
    stroke: { color: ok ? PREVIEW : PREVIEW_BAD, width: 1 },
  });
}

/** Register a door / window placement tool (the Build > Door and Window children). */
export function registerPlacementTool(spec: PlacementToolSpec): void {
  const st: PlaceState = { spec, style: null, width: null, height: null, sill: null, keepStyle: false, typeMode: false, hover: null, press: null };
  placeStates.set(spec.id, st);
  /** Door or window: the tool's own noun, or the kind of the style chosen from the library. */
  const doorish = (): boolean => {
    const k = openingStyles.get(st.style ?? spec.style ?? '')?.kind;
    return k ? k !== 'window' : spec.noun !== 'window';
  };
  registerTool({
    id: spec.id,
    label: spec.label,
    group: spec.group,
    menu: spec.menu,
    key: spec.key,
    order: spec.order,
    icon: spec.icon,
    description: spec.description,
    defaults: spec.defaults,
    hint: (app) => {
      const what = st.hover?.plan.label ?? openingStyles.get(st.style ?? spec.style ?? '')?.label ?? spec.label;
      if (st.press) {
        return st.press.c.o.kind === 'door' || st.press.c.o.kind === 'window'
          ? `${what}: move toward a jamb to put the hinges (opening side) there, across the wall to change the swing; release to place.`
          : `${what}: release to place.`;
      }
      if (st.hover?.select) return `${what}: click to select this ${st.hover.o.kind === 'window' ? 'window' : 'door'}, double-click to open it.`;
      if (st.hover?.replace) return `${what}: click to place it in this ${app.store.opening(st.hover.replace)?.kind === 'opening' ? 'doorway' : 'door'}'s opening.`;
      const door = (st.hover?.plan.kind ?? (doorish() ? 'door' : 'window')) === 'door';
      return door
        ? `${what}: click on a wall to place it — it swings toward the side you click; press and drag toward a jamb to choose the hinge side.`
        : `${what}: click on a wall to place it.`;
    },
    activate() {
      // Chief: a tool started from its own button always places its own type from its defaults.
      if (!st.keepStyle) Object.assign(st, { style: null, typeMode: false, width: null, height: null, sill: null });
      st.keepStyle = false;
      st.hover = null;
      st.press = null;
    },
    deactivate() {
      st.hover = null;
      st.press = null;
    },
    pointerMove(app, e) {
      if (st.press) {
        const pr = st.press;
        if (Math.hypot(e.p.x - pr.p0.x, e.p.y - pr.p0.y) > 4 / Math.max(app.editor.zoom, 0.05)) pr.dragged = true;
        if (pr.dragged && !pr.c.select) dragHinge(pr.c.o, pr.c.wall, e.p);
        return;
      }
      st.hover = placementCandidate(app, spec.id, e.p);
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const c = placementCandidate(app, spec.id, e.p);
      st.hover = c;
      if (!c) return;
      if (c.select) {
        app.select({ type: 'opening', id: c.select });
        return;
      }
      if (!c.replace) {
        if (!fits(c.wall, c.o.width, c.span)) {
          app.ui.toast(`That wall is too short for a ${formatLength(c.o.width)} ${c.plan.label.toLowerCase()}.`);
          return;
        }
        if (!c.ok) {
          app.ui.toast(`There isn't room for a ${formatLength(c.o.width)} ${c.plan.label.toLowerCase()} there without overlapping another door or window.`);
          return;
        }
      }
      st.press = { c, p0: e.p, dragged: false };
    },
    pointerUp(app, e) {
      if (e.button !== 0) return;
      const pr = st.press;
      st.press = null;
      if (!pr) return;
      const c = pr.c;
      const o = c.o;
      if (c.replace) {
        app.store.commit((d) => {
          const x = findOpening(d, c.replace!);
          if (!x) return;
          const keep = { id: x.id, wallId: x.wallId, offset: x.offset, width: x.width, height: x.height };
          for (const k of Object.keys(x) as (keyof Opening)[]) delete x[k];
          Object.assign(x, o, keep);
        });
        app.select(null);
      } else {
        const add2: Opening = { ...o, id: newId('o') };
        app.store.commit((d) => {
          const w = d.walls.find((x) => x.id === c.wall.id);
          if (!w) return;
          clampOpening(w, add2, c.span);
          d.openings.push(add2);
        });
      }
      st.hover = placementCandidate(app, spec.id, e.p);
    },
    doubleClick(app, e) {
      // Chief: double-click a door or window with any Door / Window tool to open it.
      const c = placementCandidate(app, spec.id, e.p);
      if (c?.select) app.editor.selectDoubleClick(e);
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.press) {
        st.press = null;
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const c = st.press?.c ?? st.hover;
      if (!c) return;
      const w = app.store.wall(c.wall.id);
      if (!w) return;
      const f = frameOf(app, c.o, w);
      if (c.select) {
        outline(d, f, true, false);
        return;
      }
      outline(d, f, c.ok || !!c.replace);
      if (c.ok || c.replace) drawPreviewSymbol(app, d, c.o, f);
    },
    idleProps(app) {
      const fields: PropSection['fields'] = [];
      const isDoorTool = doorish();
      const kind: OpeningKind = isDoorTool ? 'door' : 'window';
      const styleId = st.style ?? spec.style;
      if (spec.style === null) {
        fields.push({
          kind: 'select',
          label: 'Style',
          value: styleId ?? DEFAULT_STYLE[kind],
          options: styleOptions(openingStyles.get(styleId ?? '')?.kind ?? kind),
          set: (v) => {
            Object.assign(st, { style: v, typeMode: false, width: null, height: null, sill: null });
            app.ui.refreshPanels();
          },
        });
      } else {
        fields.push({ kind: 'info', label: 'Places', value: st.hover?.plan.label ?? spec.label });
      }
      const hv = st.hover;
      const size = hv ? { width: hv.o.width, height: hv.o.height, sill: hv.o.sill } : openingStyles.get(styleId ?? '')?.defaults;
      if (size) {
        fields.push(
          { kind: 'length', label: 'Width', value: st.width ?? size.width, min: 6, set: (v) => (st.width = v) },
          { kind: 'length', label: 'Height', value: st.height ?? size.height, min: 6, set: (v) => (st.height = v) },
        );
        if (!isDoorTool) fields.push({ kind: 'length', label: 'Sill height', value: st.sill ?? size.sill, min: 0, set: (v) => (st.sill = v) });
      }
      fields.push({
        kind: 'button',
        label: 'Use the defaults',
        run: () => {
          Object.assign(st, { width: null, height: null, sill: null });
          app.ui.refreshPanels();
        },
      });
      if (placementHooks.openDefaults) fields.push({ kind: 'button', label: `${isDoorTool ? 'Door' : 'Window'} Defaults…`, run: () => placementHooks.openDefaults?.(app, spec.id, styleId) });
      return [{ title: spec.style === null ? 'Place from Library' : spec.label, fields }];
    },
  });
}

/**
 * Start placing a given opening style (library browsers, Build menu presets).
 * With `type`, the style stands for its door or window type, which is placed
 * from that type's defaults (Build > Door > Pocket Door...).
 */
export function startPlacingOpening(app: App, styleId: string, opts: { type?: boolean } = {}): void {
  const style = openingStyles.get(styleId);
  const st = placeStates.get(PLACE_OPENING_TOOL);
  if (!style || !st) return;
  Object.assign(st, { style: styleId, typeMode: !!opts.type, width: null, height: null, sill: null, keepStyle: true });
  app.select(null);
  app.setTool(PLACE_OPENING_TOOL);
  // In case the tool was not (re)activated.
  Object.assign(st, { style: styleId, typeMode: !!opts.type, keepStyle: false });
  app.ui.refreshPanels();
}

/** The style the library tool was started with (for menu check marks). */
export function placingPreset(app: App): string | null {
  return app.tool === PLACE_OPENING_TOOL ? placeStates.get(PLACE_OPENING_TOOL)?.style ?? null : null;
}

registerPlacementTool({
  id: 'door',
  label: 'Hinged Door',
  group: 'doors',
  menu: 'Openings',
  key: 'd',
  order: 0,
  icon: '<svg viewBox="0 0 16 16"><path d="M3 14V3h1.5v11" fill="currentColor"/><path d="M4.5 3a10 10 0 0 1 9 10" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="2 1.5"/><path d="M1.5 14h13" stroke="currentColor" stroke-width="1.5"/></svg>',
  description: 'Place a hinged door from the Interior or Exterior Door Defaults; it swings toward the side you click.',
  style: 'hinged',
  noun: 'door',
});
registerPlacementTool({
  id: 'window',
  label: 'Window',
  group: 'windows',
  menu: 'Openings',
  key: 'n',
  order: 0,
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="5.5" width="13" height="5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M1.5 8h13" stroke="currentColor"/></svg>',
  description: 'Place a window from the Window Defaults.',
  style: 'double-hung',
  noun: 'window',
});
registerPlacementTool({
  id: PLACE_OPENING_TOOL,
  label: 'Place Door or Window',
  order: 99,
  style: null,
  noun: 'door',
});
