// 3D models for every door, window and opening family. Everything is built
// in the opening's local frame: x along the wall (0 at the opening's centre),
// y up from the bottom of the opening (its sill), z across the wall. Family
// builders work in an "exterior-positive" frame (z flipped so +z is always
// the outside face), which keeps casing, sills and bays simple.

import * as THREE from 'three';
import { add, scale, type Vec2 } from '../../core/geometry';
import { onMaterialsChanged } from '../../core/materials';
import type { Opening, Wall } from '../../core/model';
import type { Build3DContext, MeshMeta, OpeningFrame } from '../../core/registry';
import { wallHooks } from '../walls/index';
import { levelTees, spanTop, teeSpan, type WallSpan } from '../openings/tees';
import { leafLayout, type Rect } from './designs';
import { M, Parts, type SlotInfo, type V3 } from './parts';
import { storedDefaults } from './defaults';
import { BAY_END, BAY_POST, bayComponents, bayPolyline, type BayUnit } from './bays';
import { componentFrame, mullComponents } from './mulled';
import { hasOwnTreatments, hingedLeaves, resolve, roomBeside, sideInfo, slotDefault, specFor, type Resolved, type SideInfo } from './resolve';
import { archCurve, liteLines, offsetPolygon, offsetPolyline, openingOutline, shapeOutline, type PanePos } from './shapes';
import type { LeafDesign, Slot, StyleSpec } from './styles';
import type { CasingStyle, LiteStyle } from './types';

/** Build context for one opening. */
export interface B {
  ctx: Build3DContext;
  o: Opening;
  f: OpeningFrame;
  spec: StyleSpec;
  r: Resolved;
  side: SideInfo;
  /** Opening parts, in the exterior-positive frame. */
  P: Parts;
  /** Wall-coloured fill (arches, round windows, niche backs) in the wall frame (+z = wall's left side). */
  wallP: Parts;
  W: number;
  H: number;
  /** Half the wall thickness. */
  h: number;
  /** Spring line height (top of straight jambs). */
  sp: number;
  /** Swing side sign in the exterior-positive frame. */
  sw: 1 | -1;
  /** Hinge at the -x end. */
  hingeLeft: boolean;
}

const JAMB = 0.75;
const REVEAL = 0.5;
/** Half the mullion between a mulled unit's components (see mulled.ts). */
const MULL_HALF = 1;

/** Lite grid and muntin width of the opening being built (set per opening). */
let liteOpts: { cols: number; rows: number; muntin: number } = { cols: 0, rows: 0, muntin: 0.75 };

/** Swing angle shown in 3D (Chief: Show Open in 3D, else closed). */
const swingDeg = (b: B): number => (b.r.showOpen3d ? b.r.openAngle : 0);
/** Percent open shown in 3D. */
const openPct3d = (b: B): number => (b.r.showOpen3d ? b.r.openPct : 0);
/** The stretch of the opening's wall between the T-junctions around it. */
const spanOf = (b: B): WallSpan => teeSpan(b.f.wall, teesOf(b.ctx, b.f.wall), b.o.offset);
/** The wall's top over the opening: a raked wall's where the stretch between its T-junctions starts (a piece split there). */
const topOver = (b: B): number => spanTop(b.f.wall, spanOf(b));

const treatmentMats = new Map<string, THREE.Material>();
onMaterialsChanged(() => {
  for (const m of treatmentMats.values()) m.dispose();
  treatmentMats.clear();
});
/** A fabric material in a treatment's colour (cached). */
function fabric(color: string): THREE.Material {
  let m = treatmentMats.get(color);
  if (m) {
    treatmentMats.delete(color);
    treatmentMats.set(color, m);
    return m;
  }
  m = new THREE.MeshStandardMaterial({ color, roughness: 0.95, metalness: 0, side: THREE.DoubleSide, name: `fabric ${color}` });
  treatmentMats.set(color, m);
  return m;
}

/** World matrix of an opening's local frame. */
export function openingMatrix(f: OpeningFrame, o: Opening): THREE.Matrix4 {
  const c = add(f.wall.a, scale(f.u, o.offset));
  return M.basis([f.u.x, 0, f.u.y], [0, 1, 0], [f.n.x, 0, f.n.y], [c.x, f.floorY + o.sill, c.y]);
}

function wallFaceMaterial(wall: OpeningFrame['wall'], side: 'left' | 'right' | 'end'): string {
  for (const h of wallHooks.faceMaterial) {
    try {
      const m = h(wall, side);
      if (m) return m;
    } catch (err) {
      console.error('Wall hook failed', err);
    }
  }
  return 'paint-white';
}

// ---------------------------------------------------------------------------
// Build cache: a door or window whose data, wall, sides, defaults, materials
// and neighbours are unchanged reuses its geometry from the last build, so
// edits elsewhere don't regenerate every opening's frame, trim and glass.

type Resolver = (slot: string) => SlotInfo;
interface CachedMesh {
  geo: THREE.BufferGeometry;
  /** Material slots of the geometry groups, resolved again on reuse (materials may change). */
  slots: string[];
  /** Which resolver the slots belong to: the opening's parts or the wall fill. */
  wall: boolean;
  meta: MeshMeta;
}
interface CacheEntry {
  key: string;
  meshes: CachedMesh[];
  pass: number;
}

const buildCache = new Map<string, CacheEntry>();
let pass = 0;
let passCtx: Build3DContext | null = null;
/** Openings grouped by wallId for the current build pass (avoids O(O^2) scans). */
let passOpeningsByWall = new Map<string, Opening[]>();
/** Material overrides grouped by entity id prefix once per pass. */
let passMats = new Map<string, string[]>();
/** Per level, each wall's T-junctions in the current pass: found for all its walls at once, the first time an opening there needs them. */
let passTees = new Map<string, Map<string, number[]>>();
/** Cache statistics (tests, profiling). */
export const buildCacheStats = { hits: 0, misses: 0 };

function disposeEntry(e: CacheEntry): void {
  for (const c of e.meshes) c.geo.dispose();
}

function startPass(ctx: Build3DContext): void {
  const isFullHouse = ctx.shared?.get('fullScene') === true;
  if (isFullHouse) {
    // Only evict stale openings during full scene builds (keep a small buffer so preview builds never drop live geometries).
    for (const [id, e] of buildCache) {
      if (pass - e.pass > 2) {
        disposeEntry(e);
        buildCache.delete(id);
      }
    }
    pass++;
  }
  passCtx = ctx;
  passTees = new Map();
  passOpeningsByWall = new Map();
  for (const op of ctx.plan.openings) {
    let list = passOpeningsByWall.get(op.wallId);
    if (!list) passOpeningsByWall.set(op.wallId, (list = []));
    list.push(op);
  }
  passMats = new Map();
  for (const [k, v] of Object.entries(ctx.plan.materials)) {
    const c = k.indexOf(':');
    if (c <= 0) continue;
    const prefix = k.slice(0, c);
    let list = passMats.get(prefix);
    if (!list) passMats.set(prefix, (list = []));
    list.push(`${k}=${v}`);
  }
}

/** The T-junctions along wall w in the current pass (distances from end a, in order; tees.ts levelTees). */
function teesOf(ctx: Build3DContext, w: Wall): number[] {
  let level = passTees.get(w.levelId);
  if (!level) passTees.set(w.levelId, (level = levelTees(ctx.plan.walls.filter((x) => x.levelId === w.levelId))));
  return level.get(w.id) ?? [];
}

function cacheKey(ctx: Build3DContext, o: Opening, f: OpeningFrame, side: SideInfo, r: Resolved): string {
  const w = f.wall;
  const neighbours: [number, number][] = [];
  for (const x of passOpeningsByWall.get(w.id) ?? []) {
    if (x.id !== o.id) neighbours.push([x.offset, x.width]);
  }
  return JSON.stringify([
    o,
    w,
    f.floorY,
    side,
    storedDefaults(r.key),
    neighbours,
    passMats.get(o.id) ?? null,
    ctx.plan.materials[`${w.id}:left`] ?? wallFaceMaterial(w, 'left'),
    ctx.plan.materials[`${w.id}:right`] ?? wallFaceMaterial(w, 'right'),
    // Pocket doors stop at the wall's T-junctions.
    teesOf(ctx, w),
  ]);
}

/** Build one opening into the 3D context (`owner`: the mulled unit a component belongs to). */
export function buildOpening3d(ctx: Build3DContext, o: Opening, f: OpeningFrame, owner = o.id): void {
  if (ctx !== passCtx) startPass(ctx);
  const spec = specFor(o);
  const r = resolve(o, spec);
  const side = sideInfo(ctx.app, o, f.wall, f.u, f.n);
  const w = f.wall;
  const resolveSlot: Resolver = (slot) => {
    const key = `${o.id}:${slot}`;
    // Treatments use their own colour unless painted.
    if (slot === 'treatment' && !ctx.plan.materials[key]) return { mat: fabric(r.treatment.color), surface: key };
    return { mat: ctx.mat(key, slotDefault(spec, r, slot as Slot)), surface: key, glass: slot === 'glass' };
  };
  const resolveWall: Resolver = (slot) => {
    if (slot === 'L') return { mat: ctx.mat(`${w.id}:left`, wallFaceMaterial(w, 'left')), surface: `${w.id}:left` };
    if (slot === 'R') return { mat: ctx.mat(`${w.id}:right`, wallFaceMaterial(w, 'right')), surface: `${w.id}:right` };
    return { mat: ctx.mat(null, wallFaceMaterial(w, 'end')), surface: null };
  };
  let key = '';
  try {
    // A mulled unit is cheap itself; its components cache on their own.
    if (spec.family !== 'mulled') key = cacheKey(ctx, o, f, side, r) + owner;
  } catch {
    key = '';
  }
  const hit = key ? buildCache.get(o.id) : undefined;
  if (hit && hit.key === key) {
    buildCacheStats.hits++;
    hit.pass = pass;
    for (const c of hit.meshes) {
      const infos = c.slots.map((sl) => (c.wall ? resolveWall : resolveSlot)(sl));
      const mesh = new THREE.Mesh(c.geo, infos.map((x) => x.mat));
      mesh.userData.surfaces = infos.map((x) => x.surface);
      mesh.userData.slots = c.slots;
      ctx.add(mesh, { ...c.meta, keepUVs: true });
    }
    return;
  }
  buildCacheStats.misses++;
  const built: CachedMesh[] = [];
  const add = (mesh: THREE.Mesh, meta: MeshMeta, wall = false): void => {
    ctx.add(mesh, meta);
    built.push({ geo: mesh.geometry as THREE.BufferGeometry, slots: (mesh.userData.slots as string[]) ?? [], wall, meta });
  };
  const base = openingMatrix(f, o);
  liteOpts = { cols: r.liteCols, rows: r.liteRows, muntin: r.muntinWidth };
  const P = new Parts(resolveSlot, base.clone().multiply(M.S(1, 1, side.E)));
  const wallP = new Parts(resolveWall, base);
  const b: B = {
    ctx,
    o,
    f,
    spec,
    r,
    side,
    P,
    wallP,
    W: o.width,
    H: o.height,
    h: w.thickness / 2,
    sp: r.spring,
    sw: (side.S * side.E) as 1 | -1,
    hingeLeft: !o.hingeAtB,
  };
  FAMILY_BUILDERS[spec.family](b);
  if (r.rise > 0) archFill(b);
  if (r.shutters.style !== 'none' && side.exterior) shutters(b);
  const meta = (extra: Partial<MeshMeta> = {}): MeshMeta => ({ layer: o.kind === 'window' ? 'windows' : 'doors', ref: { type: 'opening', id: owner }, levelId: w.levelId, ...extra });
  const { solid, glass } = P.meshes();
  if (solid) add(solid, meta());
  if (glass) add(glass, meta({ shadows: false }));
  if (o.kind === 'window' && r.treatment.kind !== 'none' && TREATED.has(spec.family) && !hasOwnTreatments(o)) {
    // Curtains, blinds and shades on their own layer (Chief: "Windows, Curtains & Blinds").
    const TP = new Parts(resolveSlot, base.clone().multiply(M.S(1, 1, side.E)));
    treatments(b, TP);
    const tm = TP.meshes().solid;
    if (tm) add(tm, meta({ layer: 'window-treatments' }));
  }
  const fill = wallP.meshes().solid;
  if (fill) add(fill, { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: w.levelId }, true);
  if (key) {
    // Mark cached geometries shared so disposeTree does not dispose live buffers on rebuild or preview close.
    for (const c of built) c.geo.userData.shared = true;
    // Note: an overwritten entry may still be mounted in the live scene during a preview build; only dispose during full house builds.
    const prev = buildCache.get(o.id);
    if (prev && ctx.shared?.get('fullScene') === true) disposeEntry(prev);
    buildCache.set(o.id, { key, meshes: built, pass });
  }
}

// ---------------------------------------------------------------------------
// Wall fill

/** Fill the wall between the square head and the arch, through the wall. */
function archFill(b: B): void {
  const { W, H, h, sp, r } = b;
  const curve = archCurve(r.arch, W, r.rise, 32).map((p) => ({ x: p.x, y: p.y + sp }));
  const poly: Vec2[] = [{ x: -W / 2, y: H }, ...curve, { x: W / 2, y: H }];
  const m = curve.length;
  b.wallP.prism(poly, -b.h, h, { front: 'L', back: 'R', side: (i) => (i >= 1 && i <= m - 1 ? 'E' : null) });
}

/** Fill around a round/octagon window (rectangle minus the shape). */
function shapeFill(b: B, outline: Vec2[]): void {
  const { W, H, h } = b;
  const rect = [
    { x: -W / 2, y: 0 },
    { x: W / 2, y: 0 },
    { x: W / 2, y: H },
    { x: -W / 2, y: H },
  ];
  b.wallP.prism(rect, -h, h, { front: 'L', back: 'R', side: (_i, hole) => (hole === 0 ? null : 'E') }, [outline]);
}

// ---------------------------------------------------------------------------
// Shared pieces

/** Run fn in a frame where +z is the given face (+1 exterior, -1 interior). */
function onFace(P: Parts, face: 1 | -1, fn: () => void): void {
  if (face === 1) fn();
  else P.with(M.S(1, 1, -1), fn);
}

/** Opening outline (rect or arch) inset by d. */
function outlineInset(b: B, d: number, segments = 32): Vec2[] {
  const base = openingOutline(b.W, b.H, b.r.arch, b.r.rise, segments);
  return d ? offsetPolygon(base, -d) : base;
}

/** The arch curve inset from the opening by d (left spring to right spring), y absolute. */
function archInset(b: B, d: number, segments = 32): Vec2[] {
  const curve = archCurve(b.r.arch, b.W, b.r.rise, segments).map((p) => ({ x: p.x, y: p.y + b.sp }));
  return d ? offsetPolyline(curve, -d) : curve;
}

/** A band polygon between two offsets of a curve. */
function band(curve: Vec2[], d0: number, d1: number): Vec2[] {
  const a = offsetPolyline(curve, d0);
  const c = offsetPolyline(curve, d1);
  return [...a, ...c.reverse()];
}

/**
 * Jamb lining on both sides and the head (straight or arched), between z0
 * and z1. `bottom` adds a sill board.
 */
function lining(b: B, z0: number, z1: number, opts: { thick?: number; slot?: string; bottom?: boolean; top?: number; split?: 'left' | 'right' | 'both'; gap?: number } = {}): void {
  const { P, W, sp, r } = b;
  const t = opts.thick ?? JAMB;
  const slot = opts.slot ?? 'frame';
  const top = opts.top ?? b.H;
  const legTop = r.rise > 0 ? sp : top;
  const leg = (x0: number, x1: number, split: boolean): void => {
    if (!split) {
      P.box(x0, 0, z0, x1, legTop, z1, slot);
      return;
    }
    // Split jamb: a slot for a pocket door leaf to pass through.
    const g = opts.gap ?? 1;
    P.box(x0, 0, z0, x1, legTop, Math.max(z0, -g), slot);
    P.box(x0, 0, Math.min(z1, g), x1, legTop, z1, slot);
  };
  leg(-W / 2, -W / 2 + t, opts.split === 'left' || opts.split === 'both');
  leg(W / 2 - t, W / 2, opts.split === 'right' || opts.split === 'both');
  if (r.rise > 0) P.prism(band(archInset(b, 0), -t, 0), z0, z1, slot);
  else P.box(-W / 2 + t, top - t, z0, W / 2 - t, top, z1, slot);
  if (opts.bottom) P.box(-W / 2 + t, 0, z0, W / 2 - t, t, z1, slot);
}

type Strip = [number, number, number, number];

function casingProfile(style: CasingStyle, cw: number): Strip[] {
  switch (style) {
    case 'flat':
      return [[0, cw, 0, 0.75]];
    case 'colonial':
      return [
        [0, cw, 0, 0.5],
        [Math.max(0, cw - 0.75), cw, 0.5, 0.95],
        [0, Math.min(0.4, cw / 3), 0.5, 0.68],
      ];
    case 'brickmould':
      return [
        [0, cw, 0, 0.85],
        [cw * 0.45, cw, 0.85, 1.25],
      ];
    case 'craftsman':
      return [[0, cw, 0, 0.875]];
    default:
      return [];
  }
}

/**
 * Casing on one face. `legBottom` is where the legs start; `bottomPiece`
 * returns the casing under the opening too (picture-frame windows).
 */
function casingFace(b: B, face: 1 | -1, style: CasingStyle, cw: number, opts: { legBottom: number; bottomPiece: boolean }): void {
  if (style === 'none' || cw <= 0) return;
  const { P, W, H, h, r } = b;
  const xi = W / 2 - REVEAL;
  const yi = H - REVEAL;
  // Chief's lintel: a head board butting the side casing (exterior lintel on the outside of exterior walls).
  const lintelOn = r.rise <= 0 && (face === 1 && b.side.exterior ? r.lintel.exterior : r.lintel.interior);
  onFace(P, face, () => {
    const z = h;
    const strips = casingProfile(style, cw);
    const arch = r.rise > 0;
    if (lintelOn) {
      const depth = Math.max(...strips.map((st) => st[3]), 0.75) + 0.25;
      const ext = r.lintel.extend;
      P.box(-xi - cw - ext, yi, z, xi + cw + ext, yi + r.lintel.width, z + depth, 'casing');
      P.box(-xi - cw - ext - 0.5, yi + r.lintel.width, z, xi + cw + ext + 0.5, yi + r.lintel.width + 0.75, z + depth + 0.5, 'casing');
    }
    const curve = arch ? archInset(b, REVEAL) : [];
    for (const [d0, d1, t0, t1] of strips) {
      const yb = opts.bottomPiece ? opts.legBottom - d0 : opts.legBottom;
      const legTop = arch ? b.sp : lintelOn ? yi : yi + d0;
      // Mulled units: no leg at a mullion (the unit draws one shared mullion casing); the head runs to its centre.
      if (!b.o.mullL) P.box(-xi - d1, yb, z + t0, -xi - d0, legTop, z + t1, 'casing');
      if (!b.o.mullR) P.box(xi + d0, yb, z + t0, xi + d1, legTop, z + t1, 'casing');
      const hx0 = b.o.mullL ? -W / 2 - MULL_HALF : -xi - d1;
      const hx1 = b.o.mullR ? W / 2 + MULL_HALF : xi + d1;
      if (arch) P.prism(band(curve, d0, d1), z + t0, z + t1, 'casing');
      else if (style !== 'craftsman' && !lintelOn) P.box(hx0, yi + d0, z + t0, hx1, yi + d1, z + t1, 'casing');
      if (opts.bottomPiece) P.box(b.o.mullL ? -W / 2 - MULL_HALF : -xi - d1, opts.legBottom - d1, z + t0, b.o.mullR ? W / 2 + MULL_HALF : xi + d1, opts.legBottom - d0, z + t1, 'casing');
    }
    if (style === 'craftsman' && !arch && !lintelOn) {
      const hb = cw * 1.3;
      P.box(-xi - cw - 0.75, yi, z, xi + cw + 0.75, yi + hb, z + 1.0, 'casing');
      P.box(-xi - cw - 1.5, yi + hb, z, xi + cw + 1.5, yi + hb + 0.875, z + 1.6, 'casing');
      P.box(-xi - cw - 0.4, yi - 0.6, z, xi + cw + 0.4, yi, z + 1.15, 'casing');
    }
  });
}

/** Casing on both faces following the opening's settings and the wall (interior/exterior). */
function casings(b: B, opts: { legBottom: number; bottomPiece: boolean; interiorBottomPiece?: boolean }): void {
  const c = b.r.casing;
  const ext = b.side.exterior;
  if (c.interior) casingFace(b, -1, c.style, c.width, { legBottom: opts.legBottom, bottomPiece: opts.interiorBottomPiece ?? opts.bottomPiece });
  if (ext) {
    if (c.exterior) casingFace(b, 1, c.extStyle, c.extWidth, opts);
  } else if (c.interior) casingFace(b, 1, c.style, c.width, { legBottom: opts.legBottom, bottomPiece: opts.interiorBottomPiece ?? opts.bottomPiece });
}

function effectiveSillTrim(b: B): 'none' | 'stool-apron' | 'exterior' | 'both' {
  const s = b.r.sillTrim;
  if (s !== 'auto') return s;
  const door = b.o.kind === 'door';
  if (door) return b.side.exterior ? 'exterior' : 'none';
  if (b.o.kind === 'window') return b.side.exterior ? 'both' : 'stool-apron';
  return 'none';
}

/** Interior stool & apron and the exterior sill of a window whose unit sits between zu0..zu1. */
function windowSills(b: B, zu0: number): { stool: boolean } {
  const trim = effectiveSillTrim(b);
  const { P, W, h } = b;
  const c = b.r.casing;
  const stool = trim === 'stool-apron' || trim === 'both';
  // Mulled units: stools, aprons and sills meet at the mullion centre.
  const xl = (x: number): number => (b.o.mullL ? -W / 2 - MULL_HALF : -x);
  const xr = (x: number): number => (b.o.mullR ? W / 2 + MULL_HALF : x);
  if (stool) {
    const cw = c.interior && c.style !== 'none' ? c.width : 0;
    const xs = W / 2 - REVEAL + cw + 0.75;
    P.box(xl(xs), -0.75, -h - 1.25, xr(xs), 0, zu0, 'casing');
    const xa = W / 2 - REVEAL + cw;
    P.box(xl(xa), -0.75 - Math.max(2.5, cw * 0.9), -h - 0.6, xr(xa), -0.75, -h, 'casing');
  }
  if ((trim === 'exterior' || trim === 'both') && b.side.exterior) {
    const ecw = c.exterior && c.extStyle !== 'none' ? c.extWidth : 0;
    const xs = W / 2 - REVEAL + ecw + 1;
    P.box(xl(xs), -1.25, h - 1.5, xr(xs), 0, h + 1.75, 'casing');
  }
  return { stool };
}

// ---------------------------------------------------------------------------
// Glass and muntins

/** A glass pane (outline in x-y) centred at z = zc, with muntins on both faces. */
function pane(P: Parts, outline: Vec2[], zc: number, lites: LiteStyle, pos: PanePos, fixed: [Vec2, Vec2][] = [], t = 0.25): void {
  P.prism(outline, zc - t / 2, zc + t / 2, 'glass');
  const lines = [...liteLines(lites, outline, pos, liteOpts), ...fixed];
  const mw = liteOpts.muntin;
  for (const [a, c] of lines) {
    P.bar(a, c, mw, zc + t / 2, zc + t / 2 + 0.45, 'frame');
    P.bar(a, c, mw, zc - t / 2 - 0.45, zc - t / 2, 'frame');
  }
}

const rectPoly = (x0: number, y0: number, x1: number, y1: number): Vec2[] => [
  { x: x0, y: y0 },
  { x: x1, y: y0 },
  { x: x1, y: y1 },
  { x: x0, y: y1 },
];

/** A sash: frame members (slot) around a pane. */
function sash(P: Parts, x0: number, y0: number, x1: number, y1: number, z0: number, z1: number, m: { side: number; top: number; bottom: number }, lites: LiteStyle, pos: PanePos, slot = 'frame'): void {
  if (x1 - x0 < 2 || y1 - y0 < 2) return;
  P.box(x0, y0, z0, x0 + m.side, y1, z1, slot);
  P.box(x1 - m.side, y0, z0, x1, y1, z1, slot);
  P.box(x0 + m.side, y1 - m.top, z0, x1 - m.side, y1, z1, slot);
  P.box(x0 + m.side, y0, z0, x1 - m.side, y0 + m.bottom, z1, slot);
  pane(P, rectPoly(x0 + m.side, y0 + m.bottom, x1 - m.side, y1 - m.top), (z0 + z1) / 2, lites, pos);
}

// ---------------------------------------------------------------------------
// Door leaves

/** Build a leaf design in leaf coordinates: x 0..w, y 0..h, z -t..0. */
function leaf(b: B, design: LeafDesign, w: number, h: number, t: number, lites: LiteStyle): void {
  const P = b.P;
  const L = leafLayout(design, w, h);
  const zc = -t / 2;
  const box = (q: Rect, depth: number, slot = 'leaf'): void => P.box(q.x0, q.y0, zc - depth / 2, q.x1, q.y1, zc + depth / 2, slot);
  for (const q of L.frame) box(q, t);
  if (L.core) box(L.core, t * 0.7);
  for (const p of L.panels) {
    box(p.r, t - 0.75);
    if (p.raised) {
      // A bevelled raised field on both faces (it reads in elevations and renders).
      const inset = Math.min(1.75, (p.r.x1 - p.r.x0) / 4, (p.r.y1 - p.r.y0) / 4);
      const face = (t - 0.75) / 2;
      for (const sgn of [1, -1]) {
        P.with(M.mul(M.T(0, 0, zc), M.S(1, 1, sgn)), () => P.raised(p.r.x0, p.r.y0, p.r.x1, p.r.y1, face, face + 0.3, inset, 'leaf'));
      }
    }
  }
  for (const g of L.glass) {
    const q = g.r;
    if (design === 'glass-slab' || design === 'flush-glass') {
      pane(P, rectPoly(q.x0, q.y0, q.x1, q.y1), zc, lites, g.pos, [], t);
      continue;
    }
    // Glazing beads around the glass on both faces.
    const bead = 0.6;
    for (const s of [1, -1]) {
      const z0 = s > 0 ? zc + 0.15 : zc - 0.15 - 0.45;
      const z1 = z0 + 0.45;
      P.box(q.x0, q.y0, z0, q.x0 + bead, q.y1, z1, 'leaf');
      P.box(q.x1 - bead, q.y0, z0, q.x1, q.y1, z1, 'leaf');
      P.box(q.x0 + bead, q.y1 - bead, z0, q.x1 - bead, q.y1, z1, 'leaf');
      P.box(q.x0 + bead, q.y0, z0, q.x1 - bead, q.y0 + bead, z1, 'leaf');
    }
    pane(P, rectPoly(q.x0 + bead, q.y0 + bead, q.x1 - bead, q.y1 - bead), zc, lites, g.pos, g.fixedLites ?? []);
  }
  for (const q of L.louvers) {
    box(q, 0.6);
    const pitch = 1.6;
    const n = Math.floor((q.y1 - q.y0 - 0.5) / pitch);
    const slat = (t - 0.3) / Math.SQRT2 + 0.6;
    for (let i = 0; i < n; i++) {
      const y = q.y0 + 0.9 + i * pitch;
      P.with(M.mul(M.T(0, y, zc), M.RX(-Math.PI / 4)), () => P.box(q.x0, -0.14, -slat / 2, q.x1, 0.14, slat / 2, 'leaf'));
    }
  }
  for (const br of L.braces) {
    P.bar(br.a, br.b, br.w, 0, 0.75, 'leaf');
    P.bar(br.a, br.b, br.w, -t - 0.75, -t, 'leaf');
  }
  for (const s of L.shelves) {
    P.box(s.x0, s.y0, -t - 0.6, s.x1, s.y1, 0.6, 'leaf');
  }
}

/** Lever handle on one face of a leaf (leaf frame), at (x, y), face z, pointing toward -x (the hinge). */
function lever(P: Parts, x: number, y: number, z: number, out: 1 | -1, toward: 1 | -1 = -1): void {
  P.cylinderZ(x, y, z, z + out * 0.4, 1.3, 'hardware', 16);
  P.cylinderZ(x, y, z + out * 0.4, z + out * 1.0, 0.42, 'hardware', 10);
  const x0 = toward < 0 ? x - 4.4 : x - 0.5;
  const x1 = toward < 0 ? x + 0.5 : x + 4.4;
  P.box(x0, y - 0.32, Math.min(z + out * 0.75, z + out * 1.3), x1, y + 0.32, Math.max(z + out * 0.75, z + out * 1.3), 'hardware');
}

function handleset(P: Parts, x: number, y: number, z: number, out: 1 | -1): void {
  const zf = z + out * 0.3;
  P.box(x - 1.1, y - 4, Math.min(z, zf), x + 1.1, y + 7.5, Math.max(z, zf), 'hardware');
  P.cylinderZ(x, y + 5.5, zf, zf + out * 0.5, 0.9, 'hardware', 14);
  for (const yy of [y - 2.5, y + 3.2]) P.cylinderZ(x, yy, zf, zf + out * 1.5, 0.3, 'hardware', 8);
  P.cylinderY(x, zf + out * 1.6, y - 3.2, y + 3.9, 0.42, 'hardware', 10);
}

function hinges(P: Parts, h: number): void {
  for (const y of [7, h / 2 + 2, h - 11]) {
    P.cylinderY(0, 0.05, y, y + 3.5, 0.3, 'hardware', 8);
    P.box(-0.05, y, -0.12, 0.9, y + 3.5, 0.02, 'hardware');
  }
}

/**
 * A hinged leaf: hinge at x = hx on the swing face, free edge toward +dir,
 * opened by `angle` degrees toward the swing side. Leaf top at y = lh.
 */
function swingLeaf(b: B, hx: number, dir: 1 | -1, lw: number, lh: number, design: LeafDesign, opts: { t?: number; angle?: number; hardware?: 'lever' | 'handleset' | 'pull' | 'none'; lites?: LiteStyle; zFace?: number } = {}): void {
  const t = opts.t ?? b.r.thickness;
  const angle = ((opts.angle ?? swingDeg(b)) * Math.PI) / 180;
  const sw = b.sw;
  const zf = opts.zFace ?? b.h - 0.5;
  const X: V3 = [dir * Math.cos(angle), 0, sw * Math.sin(angle)];
  const Z: V3 = [-dir * Math.sin(angle), 0, sw * Math.cos(angle)];
  // When dir is -1 the leaf's x runs toward -x: mirror its local x so the design reads the same.
  b.P.with(M.basis(X, [0, 1, 0], Z, [hx, b.r.undercut, sw * zf]), () => {
    leaf(b, design, lw, lh, t, opts.lites ?? b.r.lites);
    const hw = opts.hardware ?? 'lever';
    if (design !== 'glass-slab') hinges(b.P, lh);
    if (hw === 'lever') {
      lever(b.P, lw - 2.6, 36, 0, 1);
      lever(b.P, lw - 2.6, 36, -t, -1);
    } else if (hw === 'handleset') {
      handleset(b.P, lw - 2.6, 37, 0, 1);
      handleset(b.P, lw - 2.6, 37, -t, -1);
    } else if (hw === 'pull') {
      for (const s of [1, -1] as const) {
        const z0 = s > 0 ? 0 : -t;
        b.P.cylinderZ(lw - 2.5, 34, z0, z0 + s * 1.4, 0.25, 'hardware', 8);
        b.P.cylinderZ(lw - 2.5, 44, z0, z0 + s * 1.4, 0.25, 'hardware', 8);
        b.P.cylinderY(lw - 2.5, z0 + s * 1.5, 31, 47, 0.45, 'hardware', 10);
      }
    }
  });
}

/** A fixed glass transom in the arch above y0 (doors with arched tops), inside the lining. */
function archTransom(b: B, y0: number, zc: number, lites: LiteStyle, slot = 'frame'): void {
  const inner = outlineInset(b, JAMB);
  const region = clipAbove(inner, y0);
  if (region.length < 3) return;
  b.P.box(-b.W / 2 + JAMB, y0 - 1.75, zc - 1.2, b.W / 2 - JAMB, y0, zc + 1.2, slot);
  const glass = offsetPolygon(region, -0.75);
  b.P.prism(region, zc - 1.2, zc + 1.2, { front: slot, back: slot, side: slot }, [glass]);
  pane(b.P, glass, zc, lites, 'single');
}

/** Keep the part of a convex polygon above y. */
export function clipAbove(poly: Vec2[], y: number): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const ip = p.y >= y;
    const iq = q.y >= y;
    if (ip) out.push(p);
    if (ip !== iq) {
      const t = (y - p.y) / (q.y - p.y);
      out.push({ x: p.x + (q.x - p.x) * t, y });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Door families

function doorTrim(b: B): void {
  lining(b, -b.h, b.h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const trim = effectiveSillTrim(b);
  if (trim === 'exterior' || trim === 'both') b.P.box(-b.W / 2 + JAMB, 0, -b.h + 0.5, b.W / 2 - JAMB, 0.6, b.h + 1.1, 'frame');
}

/** Top of the door leaves: under the head jamb, or under the transom bar of an arched head. */
function leafTop(b: B): number {
  return b.r.rise > 0 ? b.sp - 1.75 - 0.25 : b.H - JAMB - 0.25;
}

function buildHinged(b: B): void {
  doorTrim(b);
  const design = b.spec.design ?? 'six-panel';
  const lh = leafTop(b) - b.r.undercut;
  const ext = b.side.exterior;
  const hw = ext ? 'handleset' : 'lever';
  // One leaf, or a pair (hinged at the jambs or the centre; one may stay closed).
  for (const leaf of hingedLeaves(b.o, b.r, -b.W / 2 + JAMB, b.W / 2 - JAMB, b.r.pair ? 0.12 : 0.25)) {
    swingLeaf(b, leaf.hx, leaf.dir, leaf.len, lh, design, { hardware: hw, angle: leaf.swings ? swingDeg(b) : 0 });
  }
  if (b.r.rise > 0) archTransom(b, b.sp, 0, b.r.lites);
}

function buildShower(b: B): void {
  const { P, W, H, h } = b;
  // Slim metal channels instead of wood jambs.
  P.box(-W / 2, 0, -0.75, -W / 2 + 1, H, 0.75, 'hardware');
  P.box(W / 2 - 1, 0, -0.75, W / 2, H, 0.75, 'hardware');
  P.box(-W / 2, H - 1, -0.75, W / 2, H, 0.75, 'hardware');
  P.box(-W / 2, 0, -h, W / 2, 0.4, h, 'hardware');
  const hx = b.hingeLeft ? -W / 2 + 1 : W / 2 - 1;
  swingLeaf(b, hx, b.hingeLeft ? 1 : -1, W - 2.25, H - 1.75, 'glass-slab', { t: 0.375, hardware: 'pull', zFace: 0.19, lites: 'none' });
}

function buildEntry(b: B): void {
  const { P, W, h } = b;
  lining(b, -h, h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const trim = effectiveSillTrim(b);
  if (trim !== 'none') P.box(-W / 2 + JAMB, 0, -h + 0.5, W / 2 - JAMB, 0.6, h + 1.1, 'frame');
  const clear = W - 2 * JAMB;
  const post = 2.5;
  const dw = clear >= 52 ? Math.min(36, clear - 2 * post - 20) : clear;
  const sl = clear >= 52 ? (clear - dw - 2 * post) / 2 : 0;
  const topLimit = b.r.rise > 0 ? b.sp : b.H - JAMB;
  const doorH = Math.min(80, topLimit - 0.75);
  const transom = topLimit - doorH > 8 || b.r.rise > 0;
  const zu0 = -h + 0.5;
  const zu1 = Math.min(h, zu0 + 5.5);
  const zc = (zu0 + zu1) / 2;
  const x0 = -W / 2 + JAMB;
  // Mullion posts and the transom bar.
  if (sl > 0) {
    P.box(x0 + sl, 0, zu0, x0 + sl + post, transom ? doorH + 1.75 : topLimit, zu1, 'frame');
    P.box(x0 + sl + post + dw, 0, zu0, x0 + sl + 2 * post + dw, transom ? doorH + 1.75 : topLimit, zu1, 'frame');
    for (const sx of [x0, x0 + sl + 2 * post + dw]) {
      sash(P, sx, 0.6, sx + sl, transom ? doorH : topLimit, zc - 0.9, zc + 0.9, { side: 2, top: 2.5, bottom: 9 }, b.r.lites === 'none' ? 'none' : b.r.lites, 'single', 'leaf');
    }
  }
  if (transom) {
    const ty = doorH + 1.75;
    P.box(x0, doorH, zu0, -x0, ty, zu1, 'frame');
    if (b.r.rise > 0) {
      const inner = outlineInset(b, JAMB);
      const region = clipAbove(inner, ty);
      if (region.length >= 3) {
        const glass = offsetPolygon(region, -1.5);
        P.prism(region, zc - 0.9, zc + 0.9, { front: 'leaf', back: 'leaf', side: 'leaf' }, [glass]);
        pane(P, glass, zc, b.r.lites, 'single');
      }
    } else sash(P, x0, ty, -x0, topLimit, zc - 0.9, zc + 0.9, { side: 2, top: 2, bottom: 2 }, b.r.lites, 'single', 'leaf');
  }
  const doorX0 = x0 + (sl > 0 ? sl + post : 0);
  const hx = b.hingeLeft ? doorX0 : doorX0 + dw;
  swingLeaf(b, hx, b.hingeLeft ? 1 : -1, dw - 0.25, doorH - 1, b.spec.design ?? 'craftsman', { hardware: 'handleset', lites: 'none' });
}

function buildFixedDoor(b: B): void {
  doorTrim(b);
  const clear = b.W - 2 * JAMB;
  const lh = leafTop(b) - 0.5;
  b.P.with(M.T(-b.W / 2 + JAMB + 0.1, 0.5, 0.875), () => leaf(b, b.spec.design ?? 'full-lite', clear - 0.2, lh, 1.75, b.r.lites));
  if (b.r.rise > 0) archTransom(b, b.sp, 0, b.r.lites);
}

/** Exterior sliding patio door: a frame with panels in two tracks. */
function buildSliding(b: B): void {
  const { P, W, H, h } = b;
  const n = b.spec.panels ?? 2;
  const ud = Math.max(2, Math.min(6, 2 * h - 0.5));
  const zu1 = h - 0.25;
  const zu0 = zu1 - ud;
  if (zu0 > -h + 0.05) lining(b, -h, zu0);
  casings(b, { legBottom: 0, bottomPiece: false });
  const zc = (zu0 + zu1) / 2;
  const fw = 1.5;
  P.box(-W / 2, 0, zu0, -W / 2 + fw, H, zu1, 'frame');
  P.box(W / 2 - fw, 0, zu0, W / 2, H, zu1, 'frame');
  P.box(-W / 2 + fw, H - fw, zu0, W / 2 - fw, H, zu1, 'frame');
  P.box(-W / 2 + fw, 0, zu0, W / 2 - fw, 1.25, zu1 + 0.75, 'frame');
  const ov = 1.75;
  const clear = W - 2 * fw;
  const pw = (clear + ov * (n - 1)) / n;
  // The operating panel (XO / OX / OXO) runs in the inner track and slides over the fixed one.
  const op = n === 3 ? 1 : b.o.hingeAtB ? 1 : 0;
  const dir = n === 3 || op === 1 ? -1 : 1;
  for (let i = 0; i < n; i++) {
    const operable = i === op;
    const z = operable ? zc - 1.0 : zc + 1.0;
    let x0 = -W / 2 + fw + i * (pw - ov);
    if (operable) x0 += dir * (openPct3d(b) / 100) * (pw - ov);
    sash(P, x0, 1.25, x0 + pw, H - fw, z - 0.9, z + 0.9, { side: 2.75, top: 2.75, bottom: 4 }, b.r.lites, 'single', 'leaf');
    if (operable) {
      // Pull on the lock stile (the edge that closes against the jamb).
      const hxp = dir > 0 ? x0 + 1.4 : x0 + pw - 1.4;
      for (const s of [1, -1] as const) {
        P.box(hxp - 0.4, 34, z + s * 0.9, hxp + 0.4, 46, z + s * 1.6, 'hardware');
      }
    }
  }
}

/** Interior bypass (closet) doors on an overhead track. */
function buildBypass(b: B): void {
  const { P, W, h } = b;
  lining(b, -h, h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const n = b.spec.panels ?? 2;
  const clear = W - 2 * JAMB;
  const ov = 1.5;
  const lw = (clear + ov * (n - 1)) / n;
  const lh = b.H - JAMB - 1.75;
  P.box(-W / 2 + JAMB, lh + 0.25, -1.5, W / 2 - JAMB, b.H - JAMB, 1.5, 'hardware');
  for (let i = 0; i < n; i++) {
    const front = i % 2 === 1;
    let x0 = -W / 2 + JAMB + i * (lw - ov);
    if (i === 0) x0 += (openPct3d(b) / 100) * (lw - ov);
    const z = front ? 1.4 : -0.1;
    P.with(M.T(x0, 0.5, z), () => {
      leaf(b, b.spec.design ?? 'shaker', lw, lh, b.r.thickness, b.r.lites);
      for (const s of [1, -1] as const) {
        const zz = s > 0 ? 0.02 : -1.395;
        P.cylinderZ(front ? 2.2 : lw - 2.2, 38, zz, zz + s * 0.12, 0.9, 'hardware', 14);
      }
    });
  }
}

function buildPocket(b: B): void {
  const { P, W, h } = b;
  const t = b.r.thickness;
  lining(b, -h, h, { split: b.r.pair ? 'both' : b.hingeLeft ? 'left' : 'right', gap: t / 2 + 0.2 });
  casings(b, { legBottom: 0, bottomPiece: false });
  const clear = W - 2 * JAMB;
  const lh = leafTop(b) - 0.5;
  const design = b.spec.design ?? 'shaker';
  const pull = (lw: number, edgeAtMax: boolean): void => {
    const x = edgeAtMax ? lw - 1.6 : 1.6;
    for (const s of [1, -1] as const) {
      const z0 = s > 0 ? 0 : -t;
      P.box(x - 0.6, 34, z0 + (s > 0 ? 0 : -0.06), x + 0.6, 38, z0 + (s > 0 ? 0.06 : 0), 'hardware');
    }
  };
  // A leaf slides no further than the free wall beside the opening (to a T-junction at most).
  const span = spanOf(b);
  const room = (side: -1 | 1): number => Math.max(0, roomBeside(b.o, b.f.wall, b.ctx.plan.openings, side, span) - 1);
  if (b.r.pair) {
    const lw = clear / 2 + 0.5;
    const want = (openPct3d(b) / 100) * lw;
    const sa = Math.min(want, room(-1));
    const sb = Math.min(want, room(1));
    P.with(M.T(-W / 2 + JAMB - sa, 0.5, t / 2), () => {
      leaf(b, design, lw, lh, t, b.r.lites);
      pull(lw, true);
    });
    P.with(M.T(W / 2 - JAMB - lw + sb, 0.5, t / 2), () => {
      leaf(b, design, lw, lh, t, b.r.lites);
      pull(lw, false);
    });
  } else {
    const lw = clear + 0.75;
    const shift = Math.min((openPct3d(b) / 100) * clear, room(b.hingeLeft ? -1 : 1));
    // The pocket is on the hinge side.
    const x0 = b.hingeLeft ? -W / 2 + JAMB - 0.75 - shift : -W / 2 + JAMB + shift;
    P.with(M.T(x0, 0.5, t / 2), () => {
      leaf(b, design, lw, lh, t, b.r.lites);
      pull(lw, b.hingeLeft);
    });
  }
}

function buildBifold(b: B): void {
  const { P, W, h } = b;
  lining(b, -h, h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const clear = W - 2 * JAMB;
  const n = b.r.bifoldPanels || 2;
  const pw = clear / n - 0.1;
  const lh = b.H - JAMB - 1.25;
  const t = 1.125;
  const sw = b.sw;
  const a = (Math.min(85, Math.max(0, swingDeg(b))) * Math.PI) / 180;
  const zt = sw * (h - 1.25);
  P.box(-W / 2 + JAMB, lh + 0.75, zt - 0.6, W / 2 - JAMB, b.H - JAMB, zt + 0.6, 'hardware');
  const fold = (x0: number, dir: 1 | -1): void => {
    let px = x0;
    let pz = zt;
    for (let k = 0; k < 2; k++) {
      const out = k === 0 ? 1 : -1;
      const nx = px + dir * pw * Math.cos(a);
      const nz = pz + out * sw * pw * Math.sin(a);
      const m = dir > 0 ? M.alongXZ(px, pz, nx, nz, 0.5) : M.alongXZ(nx, nz, px, pz, 0.5);
      P.with(m, () => {
        P.with(M.T(0, 0, t / 2), () => leaf(b, b.spec.design ?? 'louvered', pw, lh, t, b.r.lites));
        if (k === 1) P.cylinderZ(dir > 0 ? pw - 2 : 2, 36, t / 2, t / 2 + 1.2, 0.6, 'hardware', 12);
      });
      px = nx;
      pz = nz;
    }
  };
  if (n === 4) {
    fold(-W / 2 + JAMB, 1);
    fold(W / 2 - JAMB, -1);
  } else if (b.hingeLeft) fold(-W / 2 + JAMB, 1);
  else fold(W / 2 - JAMB, -1);
}

function buildBarn(b: B): void {
  const { P, W, H, h } = b;
  lining(b, -h, h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const s = b.sw;
  const t = 1.5;
  const dw = W + 4;
  const wallTop = topOver(b) - b.o.sill;
  const dh = Math.max(24, Math.min(H + 2, wallTop - 9));
  const dir = b.hingeLeft ? -1 : 1;
  const shift = (openPct3d(b) / 100) * dw * dir;
  const trackY = dh + 2.5;
  const trackLen = dw * 2 + 4;
  const tx0 = dir < 0 ? W / 2 + 2 - trackLen : -W / 2 - 2;
  // Wall face at z = h: standoffs, a flat bar track, then the door hanging in front of it.
  const zDoor = h + 3.6;
  const wheelY = trackY + 0.75 + 1.6;
  onFace(P, s, () => {
    P.box(tx0, trackY - 0.75, h + 1.5, tx0 + trackLen, trackY + 0.75, h + 1.9, 'hardware');
    for (const x of [tx0 + 2, tx0 + trackLen / 2, tx0 + trackLen - 2]) P.cylinderZ(x, trackY, h, h + 1.5, 0.45, 'hardware', 10);
    P.box(tx0 - 0.6, trackY - 0.4, h + 1.3, tx0, trackY + 1.6, h + 2.1, 'hardware');
    P.box(tx0 + trackLen, trackY - 0.4, h + 1.3, tx0 + trackLen + 0.6, trackY + 1.6, h + 2.1, 'hardware');
    P.with(M.T(-dw / 2 + shift, 0.75, zDoor), () => {
      leaf(b, 'barn', dw, dh - 0.75, t, 'none');
      const zw = h + 1.7 - zDoor;
      for (const x of [5, dw - 5]) {
        P.box(x - 0.75, dh - 12, 0, x + 0.75, wheelY - 0.75 + 1.4, 0.25, 'hardware');
        P.cylinderZ(x, wheelY - 0.75, zw - 0.5, zw + 0.5, 1.6, 'hardware', 16);
        P.cylinderZ(x, wheelY - 0.75, zw - 0.5, 0.35, 0.3, 'hardware', 8);
      }
      const hx = dir < 0 ? dw - 4 : 4;
      P.cylinderY(hx, 1.4, 30, 46, 0.45, 'hardware', 10);
      for (const y of [31, 45]) P.cylinderZ(hx, y, 0, 1.4, 0.3, 'hardware', 8);
      P.box(hx - 0.6, 36, -t - 0.25, hx + 0.6, 40, -t, 'hardware');
    });
  });
}

function buildGarage(b: B): void {
  const { P, W, H, h } = b;
  lining(b, -h, h);
  casings(b, { legBottom: 0, bottomPiece: false });
  const zd1 = -h + 2.25;
  const zd0 = zd1 - 1.75;
  const sections = H > 90 ? 5 : 4;
  const sh = (H - JAMB) / sections;
  const across = Math.max(2, Math.round(W / 24));
  const margin = 2.5;
  // A backing behind the sections so the joints read as grooves.
  P.box(-W / 2 + JAMB, 0, zd0 - 0.3, W / 2 - JAMB, H - JAMB, zd0 - 0.05, 'leaf');
  for (let i = 0; i < sections; i++) {
    const y0 = i * sh + 0.3;
    const y1 = (i + 1) * sh - 0.3;
    const pw = (W - 2 * JAMB - margin * (across + 1)) / across;
    const glazed = i === sections - 1 && b.r.garageWindows;
    const xL = -W / 2 + JAMB;
    if (glazed) {
      // A section with windows: rails and stiles around see-through panes.
      P.box(xL, y0, zd0, -xL, y0 + margin, zd1, 'leaf');
      P.box(xL, y1 - margin, zd0, -xL, y1, zd1, 'leaf');
      for (let k = 0; k <= across; k++) {
        const xs = xL + k * (pw + margin);
        P.box(xs, y0 + margin, zd0, xs + margin, y1 - margin, zd1, 'leaf');
      }
    } else P.box(xL, y0, zd0, -xL, y1, zd1, 'leaf');
    for (let k = 0; k < across; k++) {
      const x0 = xL + margin + k * (pw + margin);
      if (glazed) {
        pane(P, rectPoly(x0, y0 + margin, x0 + pw, y1 - margin), (zd0 + zd1) / 2, b.r.lites, 'single', [], 0.2);
      } else {
        // Raised panels with bevels (Chief's default garage door has raised panels).
        P.box(x0, y0 + margin, zd1, x0 + pw, y1 - margin, zd1 + 0.15, 'leaf');
        P.raised(x0 + 0.6, y0 + margin + 0.6, x0 + pw - 0.6, y1 - margin - 0.6, zd1 + 0.15, zd1 + 0.75, 1.6, 'leaf');
      }
    }
  }
  P.box(-4, 4, zd1, 4, 5, zd1 + 1.2, 'hardware');
  // Tracks and the opener inside the garage, kept under the ceiling.
  const zi = -h;
  const ceiling = topOver(b) - b.o.sill - 0.5;
  const ty = Math.min(H + 6.5, ceiling - 1.5);
  for (const x of [-W / 2 - 1.25, W / 2 + 1.25]) {
    P.box(x - 0.75, 0, zi - 3, x + 0.75, ty + 1.5, zi - 1.5, 'hardware');
    P.box(x - 0.75, ty, zi - H - 18, x + 0.75, ty + 1.5, zi - 1.5, 'hardware');
  }
  const oy = Math.min(ty + 1.5, ceiling - 6);
  P.box(-5, oy, zi - H - 22, 5, oy + 6, zi - H - 6, 'hardware');
  P.box(-0.75, Math.min(ty + 2, ceiling - 1), zi - H - 6, 0.75, Math.min(ty + 3, ceiling), zi - 4, 'hardware');
}

// ---------------------------------------------------------------------------
// Shutters (exterior face of exterior walls) and window treatments

/** One shutter between x0 and x1 (exterior-positive frame), y0..y1, front at z. */
function shutterLeaf(P: Parts, x0: number, x1: number, y0: number, y1: number, z: number, style: string): void {
  const t = 1.1;
  const st = Math.min(1.75, (x1 - x0) / 4);
  const top = 2.5;
  const bot = 3.5;
  if (style === 'board') {
    const boards = Math.max(2, Math.round((x1 - x0) / 5));
    const bw = (x1 - x0) / boards;
    for (let i = 0; i < boards; i++) P.box(x0 + i * bw + (i ? 0.1 : 0), y0, z, x0 + (i + 1) * bw - (i < boards - 1 ? 0.1 : 0), y1, z + t, 'shutter');
    P.box(x0 + 0.75, y0 + 6, z + t, x1 - 0.75, y0 + 10, z + t + 0.75, 'shutter');
    P.box(x0 + 0.75, y1 - 10, z + t, x1 - 0.75, y1 - 6, z + t + 0.75, 'shutter');
    P.bar({ x: x0 + 1.5, y: y0 + 10 }, { x: x1 - 1.5, y: y1 - 10 }, 3, z + t, z + t + 0.75, 'shutter');
    return;
  }
  // Stiles and rails, a middle rail on tall shutters.
  P.box(x0, y0, z, x0 + st, y1, z + t, 'shutter');
  P.box(x1 - st, y0, z, x1, y1, z + t, 'shutter');
  P.box(x0 + st, y1 - top, z, x1 - st, y1, z + t, 'shutter');
  P.box(x0 + st, y0, z, x1 - st, y0 + bot, z + t, 'shutter');
  const bands: [number, number][] = [];
  if (y1 - y0 > 50) {
    const ym = y0 + (y1 - y0) * 0.45;
    P.box(x0 + st, ym - 1.5, z, x1 - st, ym + 1.5, z + t, 'shutter');
    bands.push([y0 + bot, ym - 1.5], [ym + 1.5, y1 - top]);
  } else bands.push([y0 + bot, y1 - top]);
  for (const [b0, b1] of bands) {
    if (style === 'panel') {
      P.box(x0 + st, b0, z + 0.25, x1 - st, b1, z + 0.45, 'shutter');
      P.raised(x0 + st + 0.4, b0 + 0.4, x1 - st - 0.4, b1 - 0.4, z + 0.45, z + 0.9, 1.25, 'shutter');
      continue;
    }
    P.box(x0 + st, b0, z + 0.2, x1 - st, b1, z + 0.35, 'shutter');
    const pitch = 1.5;
    for (let y = b0 + 0.9; y < b1 - 0.4; y += pitch) {
      P.with(M.mul(M.T(0, y, z + t / 2), M.RX(-Math.PI / 5)), () => P.box(x0 + st, -0.08, -0.85, x1 - st, 0.08, 0.85, 'shutter'));
    }
  }
}

function shutters(b: B): void {
  const { P, W, H, h, r } = b;
  const c = r.casing;
  const edge = c.exterior && c.extStyle !== 'none' ? W / 2 - REVEAL + c.extWidth + 0.25 : W / 2 + 0.25;
  const sw = r.shutters.width > 0 ? r.shutters.width : Math.max(8, Math.min(30, W / 2));
  const y1 = r.rise > 0 ? b.sp : H;
  const y0 = b.o.kind === 'door' ? 0 : -0.5;
  const z = h + 1.3;
  shutterLeaf(P, -edge - sw, -edge, y0, y1, z, r.shutters.style);
  shutterLeaf(P, edge, edge + sw, y0, y1, z, r.shutters.style);
}

/** Families with a window unit that can take curtains, blinds and shades. */
const TREATED = new Set(['win-fixed', 'single-hung', 'double-hung', 'casement', 'awning', 'hopper', 'win-sliding', 'shaped']);

/** A gathered fabric panel from x0 to x1, y0..y1, centred on z: soft folds in plan (smooth-shaded). */
function drape(P: Parts, x0: number, x1: number, y0: number, y1: number, z: number, amp: number): void {
  const period = 5;
  const n = Math.max(8, Math.round(((x1 - x0) / period) * 8));
  const front: Vec2[] = [];
  for (let i = 0; i <= n; i++) {
    const x = x0 + ((x1 - x0) * i) / n;
    front.push({ x, y: z + amp * Math.sin(((x - x0) / period) * Math.PI * 2) });
  }
  const back = front.map((p) => ({ x: p.x, y: p.y - 0.3 })).reverse();
  prismY(P, [...front, ...back], y0, y1, 'treatment');
}

function treatments(b: B, TP: Parts): void {
  const { W, H, h, r } = b;
  const kind = r.treatment.kind;
  const c = r.casing;
  const cw = c.interior && c.style !== 'none' ? c.width : 0;
  const zFace = -h - 1.5;
  const headTop = H + cw;
  const floor = -b.o.sill + 0.75;
  const ceiling = topOver(b) - b.o.sill - 1;
  if (kind === 'curtains' || kind === 'curtains-valance') {
    const rodY = Math.min(ceiling - 1, headTop + 4);
    const reach = W / 2 + cw + 8;
    TP.cylinderX(rodY, zFace - 2, -reach - 1, reach + 1, 0.45, 'hardware', 10);
    for (const s of [-1, 1]) TP.sphere(s * (reach + 1.4), rodY, zFace - 2, 0.9, 'hardware');
    const panel = Math.max(10, W * 0.28 + cw);
    const bottom = b.o.sill > 30 ? floor : -Math.min(4, b.o.sill);
    drape(TP, -reach, -reach + panel, bottom, rodY - 0.5, zFace - 2, 1.4);
    drape(TP, reach - panel, reach, bottom, rodY - 0.5, zFace - 2, 1.4);
  }
  if (kind === 'valance' || kind === 'curtains-valance') {
    const top = Math.min(ceiling, headTop + 7);
    const reach = W / 2 + cw + (kind === 'valance' ? 3 : 10);
    drape(TP, -reach, reach, top - 12, top, zFace - (kind === 'valance' ? 1.5 : 4.5), 0.9);
  }
  if (kind === 'blinds') {
    // Inside-mount blinds: a head rail and slats across the glass, lowered and tilted.
    const x = W / 2 - REVEAL - 0.25;
    const zb = -h + 1;
    TP.box(-x, H - REVEAL - 2, zb - 0.9, x, H - REVEAL - 0.25, zb + 0.9, 'treatment');
    for (let y = H - REVEAL - 3; y > 1; y -= 1.2) {
      TP.with(M.mul(M.T(0, y, zb), M.RX(-0.45)), () => TP.box(-x, -0.04, -0.75, x, 0.04, 0.75, 'treatment'));
    }
  }
  if (kind === 'shade') {
    // A Roman shade lowered to about 40% of the opening with soft folds.
    const x = W / 2 - REVEAL - 0.25;
    const zb = -h + 1;
    const top = H - REVEAL - 0.25;
    const bottom = top - (H - REVEAL) * 0.4;
    TP.box(-x, bottom, zb - 0.15, x, top, zb + 0.15, 'treatment');
    for (let k = 0; k < 3; k++) {
      const y = bottom + 1 + k * 3.2;
      TP.cylinderX(y, zb - 0.6, -x, x, 1.1, 'treatment', 10);
    }
  }
}

// ---------------------------------------------------------------------------
// Windows

interface UnitGeom {
  /** Window unit depth and z range (exterior-positive). */
  zu0: number;
  zu1: number;
  zc: number;
  /** Inner (glazing) outline and its rectangle part. */
  inner: Vec2[];
  cx0: number;
  cx1: number;
  cy0: number;
  cy1: number;
}

const FRAME_W = 1.5;

/** Jamb extensions, the window frame, casing and sills; returns the glazing area. */
function windowShell(b: B, outline: Vec2[] | null): UnitGeom {
  const { P, W, H, h } = b;
  const T = 2 * h;
  const ud = Math.max(Math.min(4.5, T - 1), Math.min(T * 0.8, 2.5));
  const zu1 = h - Math.min(0.5, T * 0.1);
  const zu0 = zu1 - ud;
  const shaped = !!outline;
  const unitOutline = outline ?? outlineInset(b, 0.25);
  const FW = b.r.frameWidth;
  const inner = offsetPolygon(unitOutline, -FW);
  // Jamb extensions from the unit to the interior face.
  if (zu0 > -h + 0.05) {
    if (shaped) P.prism(unitOutline, -h, zu0, { front: null, back: 'frame', side: (_i, hole) => (hole === 1 ? 'frame' : null) }, [offsetPolygon(unitOutline, -JAMB)]);
    else lining(b, -h, zu0, { bottom: true });
  }
  P.prism(unitOutline, zu0, zu1, { front: 'frame', back: 'frame', side: 'frame' }, [inner]);
  // Sill nose of the frame.
  if (!shaped) P.box(-W / 2 + 0.25, 0.25, zu1 - 0.5, W / 2 - 0.25, 0.25 + FW, zu1 + 0.75, 'frame');
  const { stool } = shaped ? { stool: false } : windowSills(b, zu0);
  const c = b.r.casing;
  if (shaped) {
    if (c.style !== 'none' && (c.interior || c.exterior)) shapedCasing(b, outline!);
  } else casings(b, { legBottom: stool ? 0 : REVEAL, bottomPiece: !stool, interiorBottomPiece: !stool });
  const cx0 = -W / 2 + 0.25 + FW;
  const cx1 = W / 2 - 0.25 - FW;
  const cy0 = 0.25 + FW;
  const cy1 = (b.r.rise > 0 ? b.sp : H - 0.25) - FW;
  return { zu0, zu1, zc: (zu0 + zu1) / 2, inner, cx0, cx1, cy0, cy1 };
}

function shapedCasing(b: B, outline: Vec2[]): void {
  const c = b.r.casing;
  const faces: [1 | -1, CasingStyle, number, boolean][] = [
    [-1, c.style, c.width, c.interior],
    [1, b.side.exterior ? c.extStyle : c.style, b.side.exterior ? c.extWidth : c.width, b.side.exterior ? c.exterior : c.interior],
  ];
  for (const [face, style, cw, on] of faces) {
    if (!on || style === 'none') continue;
    onFace(b.P, face, () => {
      const inner = offsetPolygon(outline, REVEAL);
      const outer = offsetPolygon(outline, REVEAL + cw);
      b.P.prism(outer, b.h, b.h + (style === 'brickmould' ? 1.1 : 0.75), 'casing', [offsetPolygon(inner, -REVEAL * 2)]);
    });
  }
}

/** Split [x0, x1] into n cells separated by mullions of width m. */
function cells(x0: number, x1: number, n: number, m: number): [number, number][] {
  const w = (x1 - x0 - m * (n - 1)) / n;
  return Array.from({ length: n }, (_, i) => [x0 + i * (w + m), x0 + i * (w + m) + w] as [number, number]);
}

/** The arched part of a window above its operable sashes: a bar and a fixed pane. */
function windowArchTop(b: B, g: UnitGeom): void {
  if (b.r.rise <= 0) return;
  b.P.box(g.cx0, g.cy1 - 0.25, g.zc - 1.2, g.cx1, g.cy1 + b.r.frameWidth, g.zc + 1.2, 'frame');
  const region = clipAbove(g.inner, g.cy1 + b.r.frameWidth);
  if (region.length >= 3) pane(b.P, region, g.zc, b.r.lites, 'single');
}

function buildWindow(b: B): void {
  const fam = b.spec.family;
  if (fam === 'shaped') {
    const outline = shapeOutline(b.spec.shape ?? 'round', b.W - 0.5, b.H - 0.5, 48).map((p) => ({ x: p.x, y: p.y + 0.25 }));
    // The fill's hole is the unit outline itself (kept clear of the rectangle's edges).
    shapeFill(b, outline);
    const g = windowShell(b, outline);
    pane(b.P, g.inner, g.zc, b.r.lites, 'single');
    return;
  }
  const g = windowShell(b, null);
  const { P } = b;
  const lites = b.r.lites;
  const zc = g.zc;
  switch (fam) {
    case 'win-fixed': {
      // One pane over the whole glazing area (arch included), with glazing stops.
      const stop = offsetPolygon(g.inner, -0.6);
      P.prism(g.inner, zc + 0.2, zc + 0.75, { front: 'frame', back: null, side: 'frame' }, [stop]);
      P.prism(g.inner, zc - 0.75, zc - 0.2, { front: null, back: 'frame', side: 'frame' }, [stop]);
      pane(P, stop, zc, lites, 'single');
      return;
    }
    case 'single-hung':
    case 'double-hung': {
      const n = b.W > 96 ? 3 : b.W > 54 ? 2 : 1;
      const mull = 2;
      const sw = b.r.sashWidth;
      const mid = g.cy0 + ((g.cy1 - g.cy0) * b.r.bottomSash) / 100;
      // Shown open: the lower sash slides up (single-hung: only the lower one moves).
      const lift = (openPct3d(b) / 100) * Math.max(0, mid - g.cy0 - 2 * sw);
      for (const [x0, x1] of cells(g.cx0, g.cx1, n, mull)) {
        sash(P, x0, mid - 0.6, x1, g.cy1, zc + 0.1, zc + 1.6, { side: sw, top: sw, bottom: Math.max(1, sw - 0.5) }, lites, 'upper');
        P.with(M.T(0, lift, 0), () => {
          sash(P, x0, g.cy0, x1, mid + 0.6, zc - 1.6, zc - 0.1, { side: sw, top: Math.max(1, sw - 0.5), bottom: sw + 0.75 }, b.r.topSashOnly ? 'none' : lites, 'lower');
          const cxm = (x0 + x1) / 2;
          P.box(cxm - 1.2, mid + 0.6, zc - 1.6, cxm + 1.2, mid + 1.0, zc - 0.6, 'hardware');
          for (const lx of [x0 + 5, x1 - 5]) P.box(lx - 1, g.cy0 + 0.6, zc - 2.0, lx + 1, g.cy0 + 1.4, zc - 1.6, 'hardware');
        });
      }
      for (const [, x1] of cells(g.cx0, g.cx1, n, mull).slice(0, -1)) P.box(x1, g.cy0, g.zu0, x1 + mull, g.cy1, g.zu1, 'frame');
      windowArchTop(b, g);
      return;
    }
    case 'casement':
    case 'awning':
    case 'hopper': {
      const n = fam === 'casement' ? b.spec.panels ?? 1 : 1;
      const mull = 1.75;
      const cs = cells(g.cx0, g.cx1, n, mull);
      const sw = b.r.sashWidth + 0.5;
      const ang = (swingDeg(b) * Math.PI) / 180;
      cs.forEach(([x0, x1], i) => {
        const fixed = fam === 'casement' && n === 3 && i === 1;
        // Shown open: casements swing out on their hinge side, awnings out from the top, hoppers in from the bottom.
        let m: THREE.Matrix4 | null = null;
        if (!fixed && ang > 0) {
          if (fam === 'casement') {
            const hingeAtX0 = n === 1 ? b.hingeLeft : i === 0;
            const hx = hingeAtX0 ? x0 : x1;
            const zh = zc + 0.9;
            m = M.mul(M.T(hx, 0, zh), M.RY(hingeAtX0 ? -ang : ang), M.T(-hx, 0, -zh));
          } else if (fam === 'awning') {
            const zh = zc + 0.9;
            m = M.mul(M.T(0, g.cy1, zh), M.RX(-ang), M.T(0, -g.cy1, -zh));
          } else {
            const zh = zc - 0.9;
            m = M.mul(M.T(0, g.cy0, zh), M.RX(-ang), M.T(0, -g.cy0, -zh));
          }
        }
        const build = (): void => sash(P, x0, g.cy0, x1, g.cy1, zc - 0.9, zc + 0.9, { side: sw, top: sw, bottom: sw + 0.25 }, lites, 'single');
        if (m) P.with(m, build);
        else build();
        if (fixed) return;
        const hx = fam === 'casement' ? (n === 1 ? (b.hingeLeft ? x1 - 4 : x0 + 4) : (x0 + x1) / 2) : (x0 + x1) / 2;
        const hy = fam === 'hopper' ? g.cy1 - 1.2 : g.cy0 + 1.2;
        P.box(hx - 1.5, hy - 0.6, zc - 1.6, hx + 1.5, hy + 0.6, zc - 0.9, 'hardware');
        P.box(hx - 0.3, hy - 0.3, zc - 2.4, hx + 2.6, hy + 0.3, zc - 1.6, 'hardware');
      });
      for (const [, x1] of cs.slice(0, -1)) P.box(x1, g.cy0, g.zu0, x1 + mull, g.cy1, g.zu1, 'frame');
      windowArchTop(b, g);
      return;
    }
    case 'win-sliding': {
      const n = b.spec.panels ?? 2;
      const ov = 1.5;
      const clear = g.cx1 - g.cx0;
      const widths = n === 3 ? [clear / 4 + ov / 2, clear / 2 + ov, clear / 4 + ov / 2] : [(clear + ov) / 2, (clear + ov) / 2];
      let x = g.cx0;
      const sw = b.r.sashWidth + 0.25;
      widths.forEach((w, i) => {
        const outer = n === 3 ? i === 1 : i === 1;
        const z = outer ? zc + 0.85 : zc - 0.85;
        // Shown open: the operable (inner) panels slide over the fixed one.
        const slide = outer ? 0 : (openPct3d(b) / 100) * (w - ov) * (n === 3 && i === 2 ? -1 : 1);
        P.with(M.T(slide, 0, 0), () => sash(P, x, g.cy0, x + w, g.cy1, z - 0.75, z + 0.75, { side: sw, top: sw, bottom: sw + 0.25 }, lites, 'single'));
        if (!outer) {
          const lx = n === 3 ? (i === 0 ? x + w - 1 : x + 1) : x + w - 1;
          P.box(lx - 0.4, (g.cy0 + g.cy1) / 2 - 2, z - 1.4, lx + 0.4, (g.cy0 + g.cy1) / 2 + 2, z - 0.75, 'hardware');
        }
        x += w - ov;
      });
      return;
    }
  }
}

// ---------------------------------------------------------------------------
// Bay, box, bow and garden windows

// The plan shape lives in bays.ts (shared with the plan symbol and labels).
export { bayPolyline };

/** Extrude a plan polygon (x, z) between heights y0..y1 in the current frame. */
function prismY(P: Parts, polyXZ: Vec2[], y0: number, y1: number, slots: Parameters<Parts['prism']>[3]): void {
  P.with(M.basis([1, 0, 0], [0, 0, 1], [0, 1, 0]), () => P.prism(polyXZ, y0, y1, slots));
}

function buildProjecting(b: B): void {
  const { P, W, H, h } = b;
  const fam = b.spec.family;
  const garden = fam === 'garden';
  const pts = garden ? bayPolyline('box', W, h, b.r.bayDepth, 0, 90) : bayPolyline(fam, W, h, b.r.bayDepth, b.r.bowSections, b.r.bayAngle);
  const ud = garden ? 2 : 3.5;
  const outer = offsetPolyline(pts, ud / 2);
  const innerL = offsetPolyline(pts, -ud / 2);
  innerL[0] = { x: Math.max(innerL[0].x, -W / 2 + 0.01), y: Math.min(innerL[0].y, h) };
  innerL[innerL.length - 1] = { x: Math.min(innerL[innerL.length - 1].x, W / 2 - 0.01), y: Math.min(innerL[innerL.length - 1].y, h) };
  const headY = garden ? H - 2 : H;
  // Lining across the wall and the interior casing.
  P.box(-W / 2, 0, -h, -W / 2 + JAMB, H, h, 'frame');
  P.box(W / 2 - JAMB, 0, -h, W / 2, H, h, 'frame');
  const c = b.r.casing;
  if (c.interior) casingFace(b, -1, c.style, c.width, { legBottom: 0, bottomPiece: false });
  // Seat board (stool) across the wall into the bay, and the head board.
  const seat: Vec2[] = [
    { x: -W / 2 - 1.5, y: -h - 1.25 },
    { x: W / 2 + 1.5, y: -h - 1.25 },
    { x: W / 2 + 1.5, y: -h },
    { x: W / 2, y: -h },
    ...[...innerL].reverse(),
    { x: -W / 2, y: -h },
    { x: -W / 2 - 1.5, y: -h },
  ];
  prismY(P, seat, -1.5, 0, 'casing');
  if (c.interior && c.style !== 'none') P.box(-W / 2 + REVEAL - c.width, -1.5 - 3.5, -h - 0.6, W / 2 - REVEAL + c.width, -1.5, -h, 'casing');
  const head: Vec2[] = [{ x: W / 2, y: -h }, ...[...innerL].reverse(), { x: -W / 2, y: -h }];
  if (!garden) prismY(P, head, H - 0.75, H, 'casing');
  // Component windows along each section (Chief: Center and Side types), with corner posts.
  const units = new Map<number, BayUnit>(garden ? [] : bayComponents(fam, W, h, b.r).map((k) => [k.i, k.unit]));
  const nSeg = pts.length - 1;
  for (let i = 0; i < nSeg; i++) {
    const a = pts[i];
    const q = pts[i + 1];
    const L = Math.hypot(q.x - a.x, q.y - a.y);
    if (L < 1) continue;
    P.with(M.alongXZ(a.x, a.y, q.x, q.y), () => {
      const x0 = i === 0 ? BAY_END : BAY_POST;
      const x1 = L - (i === nSeg - 1 ? BAY_END : BAY_POST);
      if (x1 - x0 < 2) return;
      const top = garden ? headY : H;
      const ring = rectPoly(x0, 0, x1, top);
      const inner = offsetPolygon(ring, -(garden ? 0.75 : FRAME_W));
      P.prism(ring, -ud / 2, ud / 2, { front: 'frame', back: 'frame', side: 'frame' }, [inner]);
      const unit = garden ? 'fixed' : units.get(i) ?? 'fixed';
      // Side units hinge on the wall's side, so they swing open beside the house.
      bayUnit(b, inner[0].x, inner[0].y, inner[2].x, inner[2].y, unit, i === nSeg - 1 ? 'right' : 'left');
    });
  }
  // Corner posts.
  for (let i = 1; i < nSeg; i++) {
    const p = pts[i];
    const s = garden ? 0.9 : 1.6;
    prismY(P, [
      { x: p.x - s, y: p.y - s },
      { x: p.x + s, y: p.y - s },
      { x: p.x + s, y: p.y + s },
      { x: p.x - s, y: p.y + s },
    ], 0, garden ? headY : H, 'frame');
  }
  // Base below the units and the projecting floor.
  const basePoly: Vec2[] = [{ x: -W / 2, y: h }, ...outer.slice(1, -1), { x: W / 2, y: h }];
  if (garden) {
    prismY(P, basePoly, -1.5, 0, 'frame');
    // Glass shelf and a sloped glass roof.
    prismY(P, offsetPolygonXZ(basePoly, -1.5), headY / 2 - 0.2, headY / 2 + 0.2, 'glass');
    gardenRoof(b, pts, headY);
  } else {
    const skirt = Math.min(12, b.o.sill + 0.01);
    if (skirt > 1) prismY(P, basePoly, -skirt, 0, { front: null, back: 'skirt', side: (i) => (i === basePoly.length - 1 ? null : 'skirt') });
    bayRoof(b, outer, H);
  }
}

/**
 * One component window of a bay, box or bow in its section's frame opening
 * (x0..x1 by y0..y1; +z outside): fixed glass, hung sashes (the lower one
 * lifts when shown open), or a casement / awning sash that swings out.
 */
function bayUnit(b: B, x0: number, y0: number, x1: number, y1: number, unit: BayUnit, hinge: 'left' | 'right'): void {
  const { P } = b;
  const lites = b.r.lites;
  switch (unit) {
    case 'fixed':
      pane(P, rectPoly(x0, y0, x1, y1), 0, lites, 'single');
      return;
    case 'double-hung':
    case 'single-hung': {
      const sw = b.r.sashWidth;
      const mid = y0 + ((y1 - y0) * b.r.bottomSash) / 100;
      const lift = (openPct3d(b) / 100) * Math.max(0, mid - y0 - 2 * sw);
      sash(P, x0, mid - 0.6, x1, y1, 0.1, 1.5, { side: sw, top: sw, bottom: Math.max(1, sw - 0.5) }, lites, 'upper');
      P.with(M.T(0, lift, 0), () => {
        sash(P, x0, y0, x1, mid + 0.6, -1.5, -0.1, { side: sw, top: Math.max(1, sw - 0.5), bottom: sw + 0.75 }, b.r.topSashOnly ? 'none' : lites, 'lower');
        const cx = (x0 + x1) / 2;
        P.box(cx - 1.2, mid + 0.6, -1.6, cx + 1.2, mid + 1.0, -0.6, 'hardware');
      });
      return;
    }
    case 'casement':
    case 'awning': {
      const ang = (swingDeg(b) * Math.PI) / 180;
      const sw = b.r.sashWidth + 0.5;
      const zh = 0.9;
      let m: THREE.Matrix4 | null = null;
      if (ang > 0) {
        if (unit === 'casement') {
          const hx = hinge === 'left' ? x0 : x1;
          m = M.mul(M.T(hx, 0, zh), M.RY(hinge === 'left' ? -ang : ang), M.T(-hx, 0, -zh));
        } else m = M.mul(M.T(0, y1, zh), M.RX(-ang), M.T(0, -y1, -zh));
      }
      const build = (): void => sash(P, x0, y0, x1, y1, -0.9, 0.9, { side: sw, top: sw, bottom: sw + 0.25 }, lites, 'single');
      if (m) P.with(m, build);
      else build();
      // Crank operator on the inside of the frame.
      const hx = unit === 'casement' ? (hinge === 'left' ? x1 - 4 : x0 + 4) : (x0 + x1) / 2;
      P.box(hx - 1.5, y0 + 0.6, -1.6, hx + 1.5, y0 + 1.8, -0.9, 'hardware');
      P.box(hx - 0.3, y0 + 0.9, -2.4, hx + 2.6, y0 + 1.5, -1.6, 'hardware');
      return;
    }
  }
}

function offsetPolygonXZ(poly: Vec2[], d: number): Vec2[] {
  return offsetPolygon(poly, d);
}

/** A hipped roof cap sloping up to the wall above the units. */
function bayRoof(b: B, outer: Vec2[], H: number): void {
  const { P, W, h } = b;
  const ov = 1.5;
  const eave = offsetPolyline(outer, ov);
  eave[0] = { x: -W / 2 - ov - 1.5, y: h };
  eave[eave.length - 1] = { x: W / 2 + ov + 1.5, y: h };
  const yE = H + 2.5;
  const room = topOver(b) - b.o.sill - yE - 1;
  const depth = Math.max(...eave.map((p) => p.y)) - h;
  const rise = Math.max(2, Math.min(depth * 0.5, room));
  const yT = yE + rise;
  // Fascia + soffit slab.
  prismY(P, eave, yE - 2.5, yE, { front: null, back: 'casing', side: (i) => (i === eave.length - 1 ? null : 'casing') });
  const n = eave.length;
  const top = eave.map((p) => ({ x: p.x, y: h }));
  const V = (p: Vec2, y: number): V3 => [p.x, y, p.y];
  const up: V3 = [0, 1, 0];
  for (let i = 0; i + 1 < n; i++) {
    const a = eave[i];
    const c = eave[i + 1];
    if (i === 0) P.tri('roof', V(a, yE), V(c, yE), V(top[1], yT), up);
    else if (i === n - 2) P.tri('roof', V(a, yE), V(c, yE), V(top[i], yT), up);
    else {
      P.tri('roof', V(a, yE), V(c, yE), V(top[i + 1], yT), up);
      P.tri('roof', V(a, yE), V(top[i + 1], yT), V(top[i], yT), up);
    }
  }
  // Ridge flashing against the wall.
  P.box(top[1].x, yT - 0.5, h, top[n - 2].x, yT + 0.3, h + 0.6, 'casing');
}

function gardenRoof(b: B, pts: Vec2[], headY: number): void {
  const { P, h } = b;
  const yW = headY + 4;
  const front = pts[1].y + 1;
  const x0 = pts[0].x - 1;
  const x1 = pts[pts.length - 1].x + 1;
  // Sloped glass top between frame rails.
  const A: V3 = [x0, headY, front];
  const B2: V3 = [x1, headY, front];
  const C: V3 = [x1, yW, h];
  const D2: V3 = [x0, yW, h];
  P.quad('glass', A, B2, C, D2, [0, 1, 0.3]);
  P.quad('glass', A, B2, C, D2, [0, -1, -0.3]);
  P.box(x0, headY - 1, front - 1, x1, headY + 0.5, front + 0.5, 'frame');
  P.box(x0, yW - 1, h, x1, yW + 0.5, h + 1, 'frame');
  // Side glass triangles above the side units.
  for (const x of [x0 + 0.5, x1 - 0.5]) {
    P.tri('glass', [x, headY, front], [x, headY, h], [x, yW, h], [x < 0 ? -1 : 1, 0, 0]);
    P.tri('glass', [x, headY, front], [x, headY, h], [x, yW, h], [x < 0 ? 1 : -1, 0, 0]);
  }
}

// ---------------------------------------------------------------------------
// Openings

function buildCased(b: B): void {
  lining(b, -b.h, b.h);
  casings(b, { legBottom: 0, bottomPiece: false });
}

function buildWrapped(b: B): void {
  // Drywall returns are the wall's own cut faces; only the arch soffit is added.
  casings(b, { legBottom: 0, bottomPiece: false });
}

function buildPassThrough(b: B): void {
  const { P, W, h } = b;
  lining(b, -h, h);
  const c = b.r.casing;
  casings(b, { legBottom: 0, bottomPiece: false });
  const cw = c.interior && c.style !== 'none' ? c.width : 0;
  const xs = W / 2 - REVEAL + cw + 1.5;
  P.box(-xs, -1.25, -h - 3, xs, 0, h + 3, 'casing');
  if (c.interior && c.style !== 'none') {
    for (const s of [-1, 1] as const) {
      const z0 = s * h;
      P.box(-W / 2 + REVEAL - cw, -1.25 - 3.5, Math.min(z0, z0 + s * 0.6), W / 2 - REVEAL + cw, -1.25, Math.max(z0, z0 + s * 0.6), 'casing');
    }
  }
}

function buildNiche(b: B): void {
  const { W, h, side } = b;
  const depth = Math.min(b.r.nicheDepth, 2 * h - 1);
  // The niche opens on the interior side (-z in the exterior-positive frame).
  const zBack = -h + depth;
  const outline = outlineInset(b, 0);
  // Back of the niche in the wall frame: wall z = E * (exterior-positive z).
  const E = side.E;
  const za = E * zBack;
  const zb = E * h;
  const backSlot = E > 0 ? 'R' : 'L';
  const farSlot = E > 0 ? 'L' : 'R';
  const z0 = Math.min(za, zb);
  const z1 = Math.max(za, zb);
  b.wallP.prism(outline, z0, z1, { front: E > 0 ? farSlot : backSlot, back: E > 0 ? backSlot : farSlot, side: null });
  // Arch fill only needs to cover the niche depth too (the rest is solid): handled by archFill (full depth).
  const trim = effectiveSillTrim(b);
  if (trim === 'stool-apron' || trim === 'both') b.P.box(-W / 2 - 1, -0.75, -h - 1.25, W / 2 + 1, 0, zBack, 'casing');
  const c = b.r.casing;
  if (c.interior && c.style !== 'none') casingFace(b, -1, c.style, c.width, { legBottom: REVEAL, bottomPiece: !(trim === 'stool-apron' || trim === 'both') });
}

// ---------------------------------------------------------------------------
// Mulled units

/** The components, with mullion posts and shared mullion casing between them and wall fill around shorter ones. */
function buildMulled(b: B): void {
  const { P, h, o } = b;
  const subs = mullComponents(o);
  for (const sub of subs) buildOpening3d(b.ctx, sub, componentFrame(b.f, sub), o.id);
  const local = (sub: Opening): { x0: number; x1: number; y0: number; y1: number } => ({
    x0: sub.offset - sub.width / 2 - o.offset,
    x1: sub.offset + sub.width / 2 - o.offset,
    y0: sub.sill - o.sill,
    y1: sub.sill + sub.height - o.sill,
  });
  const fillSlots = { front: 'L', back: 'R', side: 'E' };
  for (const sub of subs) {
    const L = local(sub);
    if (L.y1 < b.H - 0.01) b.wallP.prism(rectPoly(L.x0, L.y1, L.x1, b.H), -h, h, fillSlots);
    if (L.y0 > 0.01) b.wallP.prism(rectPoly(L.x0, 0, L.x1, L.y0), -h, h, fillSlots);
  }
  for (let k = 0; k + 1 < subs.length; k++) {
    const A = local(subs[k]);
    const N = local(subs[k + 1]);
    P.box(A.x1, 0, -h, N.x0, b.H, h, 'frame');
    if (!subs[k].mullR) continue;
    // One mullion casing over the joint on each face.
    const yb = Math.min(A.y0, N.y0);
    const yt = Math.min(A.y1, N.y1) - REVEAL;
    const rk = resolve(subs[k]);
    for (const face of [-1, 1] as const) {
      const ext = face === 1 && b.side.exterior;
      const on = ext ? rk.casing.exterior && rk.casing.extStyle !== 'none' : rk.casing.interior && rk.casing.style !== 'none';
      if (!on) continue;
      const cw = Math.max(2, Math.min(ext ? rk.casing.extWidth : rk.casing.width, 3.5));
      const xm = (A.x1 + N.x0) / 2;
      onFace(P, face, () => P.box(xm - cw / 2 - REVEAL, yb, h, xm + cw / 2 + REVEAL, yt, h + 0.75, 'casing'));
    }
  }
}

const FAMILY_BUILDERS: Record<StyleSpec['family'], (b: B) => void> = {
  mulled: buildMulled,
  hinged: buildHinged,
  double: buildHinged,
  entry: buildEntry,
  sliding: buildSliding,
  bypass: buildBypass,
  pocket: buildPocket,
  bifold: buildBifold,
  barn: buildBarn,
  garage: buildGarage,
  'fixed-door': buildFixedDoor,
  shower: buildShower,
  'win-fixed': buildWindow,
  'single-hung': buildWindow,
  'double-hung': buildWindow,
  casement: buildWindow,
  awning: buildWindow,
  hopper: buildWindow,
  'win-sliding': buildWindow,
  shaped: buildWindow,
  bay: buildProjecting,
  box: buildProjecting,
  bow: buildProjecting,
  garden: buildProjecting,
  niche: buildNiche,
  cased: buildCased,
  wrapped: buildWrapped,
  'pass-through': buildPassThrough,
};
