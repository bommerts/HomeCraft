// Walls: the 'wall' entity (move, stretch, reshape by corners, properties),
// the Wall / Interior Wall / Room / Room Divider tools, the plan drawer and
// the 3D builder (with hooks other features use to shape wall tops and
// default face materials).

import type * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Build3DContext, DragSession, Field, Handle, PropSection, Tool, ToolPointer } from '../../core/registry';
import { prismSides } from '../../core/build3d';
import { add, closestOnSegment, dist, dot, norm, perp, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import {
  addWallPieces,
  clone,
  deleteWall,
  moveJoint,
  newId,
  splitAtPoint,
  wallDir,
  wallLength,
  type Opening,
  type PlanData,
  type Wall,
} from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerFeature,
  registerLayer,
  registerProps,
  registerTool,
  registerToolGroup,
  registerWallKind,
  wallKinds,
} from '../../core/registry';
import { formatLength, parseLength } from '../../core/units';
import { clipToStrip, outlinePolygon, wallFrame, wallPieces } from './pieces';

registerLayer({ id: 'walls', name: 'Walls', group: 'Architectural', order: 30, has3d: true });
registerLayer({ id: 'walls-ghost', name: 'Floor Below (reference)', group: 'Architectural', order: 31 });
registerToolGroup({ id: 'walls', label: 'Walls', order: 10 });

const WALL_FILL = '#3b3a36';
const PREVIEW = '#2f7de1';

const findWall = (d: PlanData, id: string): Wall | undefined => d.walls.find((w) => w.id === id);

function kindLabel(kind: string | undefined): string {
  if (!kind || kind === 'wall') return 'Wall';
  return wallKinds.get(kind)?.label ?? kind;
}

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
// Dimensions shared by the overlay and the drawing tools

/** A length dimension alongside segment a-b, offset to the wall's left by `thickness / 2 + 18px`. */
export function lengthDimension(app: App, d: DrawingBuilder, a: Vec2, b: Vec2, thickness: number): void {
  if (dist(a, b) < 1) return;
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const n = perp(norm(sub(b, a)));
  const off = thickness / 2 + 18 * px;
  const sa = add(a, scale(n, off));
  const sb = add(b, scale(n, off));
  d.line(sa, sb, { color: PREVIEW });
  for (const s of [sa, sb]) d.line(add(s, scale(n, -5 * px)), add(s, scale(n, 5 * px)), { color: PREVIEW });
  d.text(scale(add(sa, sb), 0.5), formatLength(dist(a, b)), { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
}

// ---------------------------------------------------------------------------
// Joint dragging (corner handles and unselected corners)

interface WallEnd {
  id: string;
  end: 'a' | 'b';
}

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

/** Chief's hold keys while drawing or dragging [M p.195]: Ctrl = unrestricted, Shift = 45°/90° only (see holdAngles in core/editor2d). */
export function drawSnap(e: ToolPointer): { free: boolean; angleStep?: number } {
  return { free: e.ctrl, angleStep: e.shift ? Math.PI / 4 : undefined };
}

/** Pointer travel (screen px) that turns a press into a click-and-drag. */
const DRAG_PX = 6;

/**
 * Drag the joint at `from`: the wall ends there when the drag starts move
 * together (passing over or stopping on another corner never picks up that
 * corner's walls); T-joins on drop.
 */
export function jointDrag(app: App, from: Vec2): DragSession {
  const levelId = app.levelId;
  let current = { ...from };
  const ends = endsAt(app, levelId, from);
  const anchor = ends.length === 1 ? (() => {
    const w = app.store.wall(ends[0].id)!;
    return ends[0].end === 'a' ? { ...w.b } : { ...w.a };
  })() : null;
  return {
    move(_p: Vec2, e: ToolPointer) {
      const target = e.snap({ from: anchor, ...drawSnap(e), ignore: [current] }).point;
      if (dist(target, current) < 1e-6) return;
      setEnds(app.store.data, ends, target);
      current = { ...target };
    },
    end() {
      splitAtPoint(app.store.data, current, levelId);
    },
  };
}

function jointNear(app: App, screen: Vec2, tolPx = 8): Vec2 | null {
  let best: Vec2 | null = null;
  let bestD = tolPx;
  for (const w of app.store.wallsOn(app.levelId)) {
    for (const q of [w.a, w.b]) {
      const s = app.editor.planToScreen(q);
      const d = Math.hypot(s.x - screen.x, s.y - screen.y);
      if (d < bestD) {
        best = q;
        bestD = d;
      }
    }
  }
  return best ? { ...best } : null;
}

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
  title: (app, id) => kindLabel(app.store.wall(id)?.kind),
  exists: (app, id) => !!app.store.wall(id),
  levelOf: (app, id) => app.store.wall(id)?.levelId,
  remove: (d, id) => deleteWall(d, id),
  translate(d, id, delta, moving) {
    const w = findWall(d, id);
    if (!w) return;
    const movingWalls = new Set(moving.filter((r) => r.type === 'wall').map((r) => r.id));
    for (const end of ['a', 'b'] as const) {
      const j = { ...w[end] };
      for (const o of d.walls) {
        if (o.id === w.id || o.levelId !== w.levelId || movingWalls.has(o.id)) continue;
        if (samePoint(o.a, j)) o.a = add(o.a, delta);
        if (samePoint(o.b, j)) o.b = add(o.b, delta);
      }
      w[end] = add(j, delta);
    }
  },
  rotate(d, id, angle, about) {
    const w = findWall(d, id);
    if (!w) return;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const rot = (p: Vec2): Vec2 => {
      const x = p.x - about.x;
      const y = p.y - about.y;
      return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
    };
    w.a = rot(w.a);
    w.b = rot(w.b);
  },
  copy(app, id) {
    const w = app.store.wall(id);
    if (!w) return null;
    const d = app.store.data;
    const openings = clone(d.openings.filter((o) => o.wallId === id));
    const clip: WallClip = {
      wall: clone(w),
      openings,
      materials: overridesOf(d, id),
      openingMaterials: Object.fromEntries(openings.map((o) => [o.id, overridesOf(d, o.id)])),
    };
    return clip;
  },
  paste(d, data, levelId, delta) {
    const src = data as WallClip;
    if (!src?.wall) return null;
    const { id: _id, levelId: _l, a, b, thickness, height, ...extra } = src.wall;
    void _id;
    void _l;
    const pa = add(a, delta);
    const pb = add(b, delta);
    // The pasted wall may be split where it meets or crosses other walls.
    const pieces = addWallPieces(d, levelId, pa, pb, thickness, height, extra);
    if (!pieces.length) return null;
    for (const p of pieces) applyOverrides(d, p.id, src.materials);
    const u = norm(sub(pb, pa));
    for (const o of src.openings ?? []) {
      const at = add(pa, scale(u, o.offset));
      const host = pieces.find((p) => closestOnSegment(at, p.a, p.b).d < 1);
      if (!host) continue;
      const id = newId('o');
      d.openings.push({ ...o, id, wallId: host.id, offset: dist(host.a, at) });
      applyOverrides(d, id, src.openingMaterials?.[o.id]);
    }
    return pieces[0].id;
  },
  handles(app, id): Handle[] {
    const w = app.store.wall(id);
    if (!w) return [];
    return [w.a, w.b].map((p) => ({
      p: { ...p },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => jointDrag(a, { ...p }),
    }));
  },
  drag(app, id, start) {
    const w = app.store.wall(id);
    if (!w) return null;
    const a0 = { ...w.a };
    const b0 = { ...w.b };
    // The ends that move are fixed when the drag starts, so moving over other
    // corners never drags their walls along.
    const endsA = endsAt(app, w.levelId, a0);
    const endsB = endsAt(app, w.levelId, b0);
    const n = perp(norm(sub(b0, a0)));
    let last = 0;
    return {
      move(p) {
        const along = Math.round(dot(sub(p, start), n));
        if (along === last) return;
        last = along;
        const d = app.store.data;
        setEnds(d, endsA, add(a0, scale(n, along)));
        setEnds(d, endsB, add(b0, scale(n, along)));
      },
    };
  },
  overlay(app, id, d) {
    const w = app.store.wall(id);
    if (w) lengthDimension(app, d, w.a, w.b, w.thickness);
  },
});

// Dragging an unselected wall corner reshapes the walls that meet there.
registerFeature({
  id: 'walls',
  init(app) {
    app.editor.pressHooks.push((a, e, hit) => {
      if (hit && hit.type !== 'wall' && hit.type !== 'room') return null;
      const j = jointNear(a, e.screen);
      return j ? () => jointDrag(a, j) : null;
    });
  },
});

// ---------------------------------------------------------------------------
// Properties

function kindOptions(): { value: string; label: string }[] {
  const kinds = [{ value: 'wall', label: 'Wall' }, ...wallKinds.all().map((k) => ({ value: k.id, label: k.label }))];
  return kinds.filter((k, i) => kinds.findIndex((q) => q.value === k.value) === i);
}

registerProps({
  id: 'wall',
  type: 'wall',
  order: 0,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    const edit = (fn: (x: Wall, d: PlanData) => void): void =>
      app.store.commit((d) => {
        const x = findWall(d, w.id);
        if (x) fn(x, d);
      });
    return {
      title: kindLabel(w.kind),
      order: 0,
      fields: [
        {
          kind: 'length',
          label: 'Length',
          value: wallLength(w),
          min: 1,
          set: (len) => edit((x, d) => moveJoint(d, x.levelId, x.b, add(x.a, scale(wallDir(x), len)))),
        },
        { kind: 'length', label: 'Thickness', value: w.thickness, min: 0.5, set: (t) => edit((x) => (x.thickness = t)) },
        { kind: 'length', label: 'Height', value: w.height, min: 6, set: (h) => edit((x) => (x.height = h)) },
        {
          kind: 'select',
          label: 'Kind',
          value: w.kind ?? 'wall',
          options: kindOptions(),
          set: (k) => edit((x) => (k === 'wall' ? delete x.kind : (x.kind = k))),
        },
        { kind: 'button', label: 'Delete wall', danger: true, run: () => app.editor.deleteSelection() },
      ],
    };
  },
});

// ---------------------------------------------------------------------------
// Plan drawer

registerDrawer({
  id: 'walls',
  order: 30,
  draw(app, d, level, opts) {
    const outlines = app.store.outlines(level.id);
    const openings = app.store.openingsOn(level.id);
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
        const { pieces } = wallPieces(
          w,
          outline,
          openings.filter((o) => o.wallId === w.id),
        );
        for (const p of pieces) d.polygon(p.poly, { fill: WALL_FILL });
      });
    }
  },
});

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
    for (const level of ctx.plan.levels) {
      const outlines = store.outlines(level.id);
      const elev = level.elevation;
      // Walls above the bottom level run down through the floor structure so the rim is closed.
      const y0 = store.levelBelow(level.id) ? elev - level.floorThickness : elev;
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
        const { pieces, gaps } = wallPieces(
          w,
          outline,
          [...store.data.openings.filter((o) => o.wallId === w.id), ...wallCuts(store.data, w)],
        );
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
          const sillY = elev + o.sill;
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
// Tools

interface NewWallSettings {
  thickness: number | null;
  height: number | null;
  kind: string;
  /** Use the plan's interior wall thickness by default. */
  interior: boolean;
}
const exteriorSettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: false };
const interiorSettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: true };

/** Thickness of a new wall: typed value, else the kind's default, else the plan's exterior/interior default. */
function wallThickness(app: App, kind: string, set: NewWallSettings): number {
  const s = app.store.data.settings;
  return set.thickness ?? wallKinds.get(kind)?.defaults?.thickness ?? (set.interior ? s.interiorWallThickness : s.exteriorWallThickness);
}

function wallHeight(app: App, kind: string, set: NewWallSettings): number {
  return set.height ?? wallKinds.get(kind)?.defaults?.height ?? app.level().height;
}

function newWallFields(app: App, kindFixed: string | null, set: NewWallSettings): PropSection[] {
  const kind = kindFixed ?? set.kind;
  const fields: Field[] = [];
  fields.push({
    kind: 'length',
    label: 'Thickness',
    value: wallThickness(app, kind, set),
    min: 0.5,
    set: (t) => {
      set.thickness = t;
    },
  });
  fields.push({
    kind: 'length',
    label: 'Height',
    value: wallHeight(app, kind, set),
    min: 6,
    set: (h) => {
      set.height = h;
    },
  });
  if (!kindFixed) {
    fields.push({
      kind: 'select',
      label: 'Kind',
      value: set.kind,
      options: kindOptions(),
      set: (k) => {
        set.kind = k;
        // A different kind starts from its own defaults.
        set.thickness = null;
        set.height = null;
        app.ui.refreshPanels();
      },
    });
  }
  fields.push({
    kind: 'button',
    label: 'Use plan defaults',
    run: () => {
      set.thickness = null;
      set.height = null;
      app.ui.refreshPanels();
    },
  });
  const title = kindFixed === 'divider' ? 'New room dividers' : set.interior ? 'New interior walls' : 'New walls';
  return [{ title, fields }];
}

/** Chain-drawing tool (walls, interior walls and room dividers). */
function chainTool(opts: {
  id: string;
  label: string;
  key?: string;
  order: number;
  kind: string | null;
  settings: NewWallSettings;
  icon: string;
  menu: string;
}): Tool {
  const st = {
    chainStart: null as Vec2 | null,
    last: null as Vec2 | null,
    snap: null as Vec2 | null,
    typed: '',
    /** Walls drawn in the current chain. */
    drawn: 0,
    /** The press of a possible click-and-drag. */
    press: null as { screen: Vec2 } | null,
  };
  let subscribed = false;
  const kindOf = (): string => opts.kind ?? opts.settings.kind;
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
  const finish = (app: App): void => {
    st.chainStart = null;
    st.last = null;
    st.typed = '';
    st.drawn = 0;
    showTyped(app);
    app.editor.updateStatus();
  };
  const placePoint = (app: App, pt: Vec2): void => {
    if (!st.last) {
      st.chainStart = pt;
      st.last = pt;
      st.drawn = 0;
      return;
    }
    if (dist(pt, st.last) < 1) return;
    const from = st.last;
    const kind = kindOf();
    const t = wallThickness(app, kind, opts.settings);
    const h = wallHeight(app, kind, opts.settings);
    app.store.commit((d) => addWallPieces(d, app.levelId, from, pt, t, h, kind === 'wall' ? {} : { kind }));
    st.drawn += 1;
    st.typed = '';
    showTyped(app);
    if (st.chainStart && samePoint(pt, st.chainStart)) finish(app);
    else st.last = pt;
  };
  return {
    id: opts.id,
    label: opts.label,
    group: 'walls',
    menu: opts.menu,
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    hint: () =>
      st.last
        ? `Release (or click) at the next corner, or type a length (e.g. 12'6 or 3.2m) and press Enter. Double-click, right-click or Esc finishes. Shift: 45°/90° only; Ctrl: any angle.`
        : `Click and drag to draw ${opts.kind === 'divider' ? 'a room divider' : opts.settings.interior ? 'an interior wall' : 'a wall'} (or click each corner). Shift: 45°/90° only; Ctrl: any angle.`,
    activate(app) {
      if (subscribed) return;
      subscribed = true;
      // Undo/redo (or any other edit) can remove the wall the chain ends on:
      // end the chain instead of continuing from a corner that no longer exists.
      app.store.onChange(() => {
        const last = st.last;
        if (app.tool !== opts.id || !last || st.drawn === 0) return;
        if (!app.store.wallsOn(app.levelId).some((w) => samePoint(w.a, last) || samePoint(w.b, last))) finish(app);
      });
    },
    deactivate: (app) => finish(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        finish(app);
        return;
      }
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      placePoint(app, s.point);
      st.snap = s.point;
      st.press = { screen: e.screen };
    },
    pointerMove(_app, e) {
      st.snap = e.snap({ from: st.last, ...drawSnap(e) }).point;
    },
    // Chief: click and drag a wall to its length; releasing creates it [M p.195, p.374].
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!press || !st.last || e.button !== 0) return;
      if (Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) <= DRAG_PX) return; // a click: keep clicking corners
      const s = e.snap({ from: st.last, ...drawSnap(e) });
      const before = st.drawn;
      placePoint(app, s.point);
      // One drag draws one wall; the next drag (from its end, which snaps) draws the next.
      if (st.drawn > before) finish(app);
    },
    doubleClick: (app) => finish(app),
    keyDown(app, e) {
      if (!st.last) return false;
      if (e.ctrlKey || e.metaKey || e.altKey) return false;
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        // Swallowed while drawing so an extra press never deletes anything else.
        if (st.typed) {
          st.typed = st.typed.slice(0, -1);
          showTyped(app);
        }
        return true;
      }
      if (e.key === 'Enter') {
        const L = parseLength(st.typed);
        if (L === null || L <= 0) {
          st.typed = '';
          showTyped(app);
          return true;
        }
        const target = st.snap ?? app.editor.mouse;
        let dir = norm(sub(target, st.last));
        if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
        placePoint(app, add(st.last, scale(dir, L)));
        return true;
      }
      if (e.key === 'Escape') {
        finish(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = st.last;
      const b = st.snap;
      if (!a || !b || dist(a, b) < 0.5) return;
      const kind = kindOf();
      const t = wallThickness(app, kind, opts.settings);
      const n = perp(norm(sub(b, a)));
      if (kind === 'divider') d.line(a, b, { color: PREVIEW, width: 1.5, dash: [6, 4] });
      else {
        const h = t / 2;
        d.polygon([add(a, scale(n, h)), add(b, scale(n, h)), sub(b, scale(n, h)), sub(a, scale(n, h))], {
          fill: 'rgba(47,125,225,0.35)',
          stroke: { color: PREVIEW, width: 1 },
        });
      }
      lengthDimension(app, d, a, b, t);
    },
    idleProps: (app) => newWallFields(app, opts.kind, opts.settings),
  };
}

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
    icon: '<svg viewBox="0 0 16 16"><path d="M1.5 8h13" stroke="currentColor" stroke-width="1.6" stroke-dasharray="3 2"/></svg>',
  }),
);

// Room: drag (or click-click) a rectangle to create four joined walls.
const roomState = { start: null as Vec2 | null, end: null as Vec2 | null, dragging: false };

function roomRect(a: Vec2, b: Vec2): Vec2[] {
  return [v(a.x, a.y), v(b.x, a.y), v(b.x, b.y), v(a.x, b.y)];
}

registerTool({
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
  idleProps: (app) => newWallFields(app, null, exteriorSettings),
});

function createRoom(app: App, a: Vec2, b: Vec2): void {
  roomState.start = null;
  roomState.end = null;
  roomState.dragging = false;
  if (Math.abs(b.x - a.x) < 12 || Math.abs(b.y - a.y) < 12) return;
  const pts = roomRect(a, b);
  const kind = exteriorSettings.kind;
  const t = wallThickness(app, kind, exteriorSettings);
  const h = wallHeight(app, kind, exteriorSettings);
  app.store.commit((d) => {
    for (let i = 0; i < 4; i++) addWallPieces(d, app.levelId, pts[i], pts[(i + 1) % 4], t, h, kind === 'wall' ? {} : { kind });
  });
}
