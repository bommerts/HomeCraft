// Doors, windows and cased openings set into walls: the 'opening' entity
// (slide along / hop between walls, flip, properties), the Door and Window
// tools, the core opening styles (hinged door, double-hung window, cased
// opening), the plan drawer and the 3D builder.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Build3DContext, MeshMeta, OpeningFrame, OpeningStyle, PropSection } from '../../core/registry';
import { add, closestOnSegment, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clampOpening, clone, deleteOpening, newId, pointOnWall, wallDir, wallLength, type Opening, type OpeningKind, type PlanData, type Wall } from '../../core/model';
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
import type { DrawingBuilder } from '../../core/drawing';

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
 */
export function freeOffset(w: Wall, openings: Opening[], width: number, want: number, exceptId?: string): number | null {
  const L = wallLength(w);
  const margin = Math.min(w.thickness / 2 + 1, L / 4);
  const lo = margin + width / 2;
  const hi = L - margin - width / 2;
  if (hi < lo - 1e-6) return null;
  let free: [number, number][] = [[lo, Math.max(lo, hi)]];
  for (const o of openings) {
    if (o.wallId !== w.id || o.id === exceptId) continue;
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

/** Nearest opening-capable wall on a level within maxD of p. */
function nearestWall(app: App, levelId: string, p: Vec2, maxD: number): { wall: Wall; point: Vec2; d: number } | null {
  let best: { wall: Wall; point: Vec2; d: number } | null = null;
  for (const w of app.store.wallsOn(levelId)) {
    if (!hostsOpenings(w)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    const limit = maxD + w.thickness / 2;
    if (c.d < limit && (!best || c.d < best.d)) best = { wall: w, point: c.point, d: c.d };
  }
  return best;
}

function fits(w: Wall, width: number): boolean {
  return wallLength(w) >= width + w.thickness + 2;
}

// ---------------------------------------------------------------------------
// Entity type

registerEntityType({
  id: 'opening',
  title: (app, id) => {
    const o = app.store.opening(id);
    return o ? styleOf(o)?.label ?? (o.kind === 'door' ? 'Door' : o.kind === 'window' ? 'Window' : 'Opening') : 'Opening';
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
    o.offset += dot(delta, wallDir(w));
    clampOpening(w, o);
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
    const p = add(src.at, delta);
    let best: { w: Wall; c: Vec2; dd: number } | null = null;
    for (const w of d.walls) {
      if (w.levelId !== levelId || !hostsOpenings(w)) continue;
      const c = closestOnSegment(p, w.a, w.b);
      if (c.d < 24 + w.thickness / 2 && (!best || c.d < best.dd)) best = { w, c: c.point, dd: c.d };
    }
    if (!best || !fits(best.w, src.opening.width)) return null;
    const offset = freeOffset(best.w, d.openings, src.opening.width, dot(sub(best.c, best.w.a), wallDir(best.w)));
    if (offset === null) return null;
    const o: Opening = { ...clone(src.opening), id: newId('o'), wallId: best.w.id, offset };
    clampOpening(best.w, o);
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
        // Hop to another wall when the cursor is clearly nearer to it (and there is room).
        const near = nearestWall(app, levelId, p, 12);
        if (near && near.wall.id !== w.id && fits(near.wall, o.width)) {
          const cur = closestOnSegment(p, w.a, w.b).d;
          const there = freeOffset(near.wall, d.openings, o.width, Math.round(dot(sub(p, near.wall.a), wallDir(near.wall))), o.id);
          if (near.d + 2 < cur && there !== null) {
            o.wallId = near.wall.id;
            w = d.walls.find((x) => x.id === near.wall.id)!;
          }
        }
        // Slide along the wall, stopping short of other doors and windows.
        const want = Math.round(dot(sub(p, w.a), wallDir(w)));
        const at = freeOffset(w, d.openings, o.width, want, o.id);
        if (at !== null) o.offset = at;
        clampOpening(w, o);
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
          fn(x);
          clampOpening(w, x);
          // A wider opening may shift along the wall, but never over another one.
          const at = freeOffset(w, d.openings, x.width, x.offset, x.id);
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
// Door / Window tools

interface PlaceSettings {
  style: string | null;
  width: number | null;
  height: number | null;
  sill: number | null;
}
const settings: Record<'door' | 'window', PlaceSettings> = {
  door: { style: null, width: null, height: null, sill: null },
  window: { style: null, width: null, height: null, sill: null },
};
const hover: { kind: 'door' | 'window' | null; wallId: string | null; offset: number; ok: boolean } = { kind: null, wallId: null, offset: 0, ok: false };

/**
 * Size of new openings: values typed in the tool settings, else the picked
 * style's own size (a 60" double door, a 96" garage door...), else the plan's
 * default door/window size for the kind's default style.
 */
function resolved(app: App, kind: 'door' | 'window'): { style: OpeningStyle | undefined; width: number; height: number; sill: number; okind: OpeningKind } {
  const s = settings[kind];
  const style = openingStyles.get(s.style ?? DEFAULT_STYLE[kind]);
  const ps = app.store.data.settings;
  const base = kind === 'door' ? { ...ps.door, sill: 0 } : ps.window;
  const okind: OpeningKind = style?.kind ?? kind;
  const own = style && style.id !== DEFAULT_STYLE[kind] ? style.defaults : null;
  return {
    style,
    okind,
    width: s.width ?? own?.width ?? base.width,
    height: s.height ?? own?.height ?? base.height,
    sill: okind === 'door' ? 0 : s.sill ?? own?.sill ?? (okind === 'opening' ? 0 : base.sill),
  };
}

/** Start the Door or Window tool placing a given opening style (for door/window library browsers). */
export function startPlacingOpening(app: App, styleId: string): void {
  const style = openingStyles.get(styleId);
  if (!style) return;
  const kind = style.kind === 'window' ? 'window' : 'door';
  settings[kind] = { style: styleId, width: null, height: null, sill: null };
  app.select(null);
  if (app.tool === kind) app.editor.setTool(kind);
  else app.setTool(kind);
  app.ui.refreshPanels();
}

function placementOn(app: App, p: Vec2, width: number): { wall: Wall; offset: number; free: number | null } | null {
  const hit = nearestWall(app, app.levelId, p, 24 / Math.max(app.editor.zoom, 0.05) + 6);
  if (!hit) return null;
  const offset = Math.round(dot(sub(hit.point, hit.wall.a), wallDir(hit.wall)));
  return { wall: hit.wall, offset, free: freeOffset(hit.wall, app.store.data.openings, width, offset) };
}

function openingTool(kind: 'door' | 'window', key: string, icon: string): void {
  registerTool({
    id: kind,
    label: kind === 'door' ? 'Door' : 'Window',
    group: kind === 'door' ? 'doors' : 'windows',
    menu: 'Openings',
    key,
    order: 0,
    icon,
    hint: () => `Click on a wall to add a ${kind}. Shift+click keeps the exact position.`,
    deactivate() {
      hover.kind = null;
    },
    pointerMove(app, e) {
      const pl = placementOn(app, e.p, resolved(app, kind).width);
      hover.kind = pl ? kind : null;
      hover.wallId = pl?.wall.id ?? null;
      hover.offset = pl ? pl.free ?? pl.offset : 0;
      hover.ok = !!pl && pl.free !== null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const r = resolved(app, kind);
      const pl = placementOn(app, e.p, r.width);
      if (!pl) return;
      const w = pl.wall;
      if (!fits(w, r.width)) {
        app.ui.toast(`That wall is too short for a ${formatLength(r.width)} ${kind}.`);
        return;
      }
      if (pl.free === null) {
        app.ui.toast(`There isn't room for a ${formatLength(r.width)} ${kind} there without overlapping another door or window.`);
        return;
      }
      const o: Opening = { id: newId('o'), wallId: w.id, kind: r.okind, offset: pl.free, width: r.width, height: r.height, sill: r.sill };
      if (r.style && r.style.id !== DEFAULT_STYLE[r.okind]) o.style = r.style.id;
      o.height = Math.min(o.height, w.height - o.sill - 2);
      app.store.commit((d) => {
        clampOpening(w, o);
        d.openings.push(o);
      });
    },
    overlay(app, d) {
      if (hover.kind !== kind || !hover.wallId) return;
      const w = app.store.wall(hover.wallId);
      if (!w) return;
      const r = resolved(app, kind);
      const u = wallDir(w);
      const n = perp(u);
      const L = wallLength(w);
      const off = Math.max(r.width / 2, Math.min(L - r.width / 2, hover.offset));
      const c0 = pointOnWall(w, off - r.width / 2);
      const c1 = pointOnWall(w, off + r.width / 2);
      const h = w.thickness / 2 + 1;
      const ok = fits(w, r.width) && hover.ok;
      d.polygon([add(c0, scale(n, h)), add(c1, scale(n, h)), sub(c1, scale(n, h)), sub(c0, scale(n, h))], {
        fill: ok ? 'rgba(47,125,225,0.3)' : 'rgba(194,65,45,0.3)',
        stroke: { color: ok ? '#2f7de1' : '#c2412d', width: 1 },
      });
    },
    idleProps(app) {
      const r = resolved(app, kind);
      const s = settings[kind];
      const fields: PropSection['fields'] = [
        {
          kind: 'select',
          label: 'Style',
          value: r.style?.id ?? DEFAULT_STYLE[kind],
          options: styleOptions(kind),
          set: (v) => {
            // A different style starts from its own size.
            settings[kind] = { style: v, width: null, height: null, sill: null };
            app.ui.refreshPanels();
          },
        },
        { kind: 'length', label: 'Width', value: r.width, min: 6, set: (v) => (s.width = v) },
        { kind: 'length', label: 'Height', value: r.height, min: 6, set: (v) => (s.height = v) },
      ];
      if (r.okind !== 'door') fields.push({ kind: 'length', label: 'Sill height', value: r.sill, min: 0, set: (v) => (s.sill = v) });
      fields.push({
        kind: 'button',
        label: 'Use plan defaults',
        run: () => {
          settings[kind] = { style: s.style, width: null, height: null, sill: null };
          app.ui.refreshPanels();
        },
      });
      return [{ title: kind === 'door' ? 'New doors' : 'New windows', fields }];
    },
  });
}

openingTool('door', 'd', '<svg viewBox="0 0 16 16"><path d="M3 14V3h1.5v11" fill="currentColor"/><path d="M4.5 3a10 10 0 0 1 9 10" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="2 1.5"/><path d="M1.5 14h13" stroke="currentColor" stroke-width="1.5"/></svg>');
openingTool('window', 'n', '<svg viewBox="0 0 16 16"><rect x="1.5" y="5.5" width="13" height="5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M1.5 8h13" stroke="currentColor"/></svg>');

