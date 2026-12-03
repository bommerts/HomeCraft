// Wall framing: bottom plate(s), double top plate, studs on centre, 3-stud
// corners and T backing, and around each opening king + jack studs, a
// built-up header, cripples above it and (windows) a rough sill with
// cripples below. Walls whose top follows a profile (gable ends under roof
// planes) get sloped top plates and studs that run up to them.

import { add, dot, lineIntersect, norm, perp, POINT_EPS, scale, sub, samePoint, type Vec2 } from '../../core/geometry';
import { wallLength, type Opening, type PlanData, type PlanStore, type Wall } from '../../core/model';
import { wallKindOf } from '../../core/registry';
import type { WallType } from '../../core/shared';
import { roughOpening } from '../openings/rough';
import { isRaked } from '../walls/data';
import { headerLabel, headerSize, LUMBER, lumber } from './lumber';
import { at3, dir3, norm3, UP, type Member } from './members';
import type { FramingSettings } from './settings';

/** A wall's top as (s, absolute y) points sorted by s, or null when flat. */
export type TopProfile = { s: number; y: number }[] | null;

/** The stud layer of a framed wall. */
export interface WallStrip {
  wall: Wall;
  length: number;
  u: Vec2;
  n: Vec2;
  /** Offset of the stud layer's centre from the wall centreline, along n (the wall's left). */
  c: number;
  /** Stud size id and its actual depth across the wall. */
  size: string;
  depth: number;
  spacing: number;
  exterior: boolean;
  /** Wall type framing layer (when the wall has a type). */
  typed: boolean;
}

const MASONRY = /concrete|block|brick|stone|stucco-block|cmu|icf/i;
const UNFRAMED_KIND = /foundation|retaining|railing|fence|footing|curb|glass|log/i;

/** The wall's type, if it has one. */
export function wallTypeOf(d: PlanData, w: Wall): WallType | undefined {
  return w.typeId ? d.wallTypes?.find((t) => t.id === w.typeId) : undefined;
}

/** Does this wall get stud framing? (Not dividers, railings, foundation/masonry walls.) */
export function isFramedWall(d: PlanData, w: Wall): boolean {
  const kind = wallKindOf(w);
  if (kind.hostsOpenings === false || kind.boundsRooms === false) return false;
  const id = w.kind ?? 'wall';
  if (id !== 'wall' && (UNFRAMED_KIND.test(id) || UNFRAMED_KIND.test(kind.label))) return false;
  const type = wallTypeOf(d, w);
  if (type) {
    if (type.use === 'foundation' || type.use === 'railing') return false;
    const framing = type.layers.find((l) => l.role === 'framing');
    if (!framing) {
      const main = type.layers[type.main];
      if (!main || MASONRY.test(main.material) || MASONRY.test(main.name)) return false;
    }
  }
  return w.thickness >= 2.5;
}

/**
 * The straight run a wall belongs to: walls that continue it in line through
 * the joints where other walls meet it (walls stay whole there, as in Chief,
 * but older plans have them split there), so a Bearing Wall setting applies
 * to the whole wall a user sees.
 */
export function collinearRun(d: PlanData, w: Wall): Wall[] {
  const u = norm(sub(w.b, w.a));
  const run = [w];
  const seen = new Set([w.id]);
  for (let i = 0; i < run.length; i++) {
    const cur = run[i];
    for (const o of d.walls) {
      if (seen.has(o.id) || o.levelId !== w.levelId || (o.kind ?? 'wall') !== (w.kind ?? 'wall')) continue;
      const v = norm(sub(o.b, o.a));
      if (Math.abs(u.x * v.y - u.y * v.x) > 0.01) continue;
      if (!(samePoint(o.a, cur.a) || samePoint(o.a, cur.b) || samePoint(o.b, cur.a) || samePoint(o.b, cur.b))) continue;
      seen.add(o.id);
      run.push(o);
    }
  }
  return run;
}

/** A wall's height (its top above its floor) at s along it from end a: a raked wall slopes from end to end. */
export function wallTopAt(w: Wall, s: number): number {
  const L = wallLength(w);
  return isRaked(w) && L > 1e-9 ? w.height + ((w.heightB! - w.height) * s) / L : w.height;
}

/**
 * Where the pieces of a wall split at its T's would start between s0 and s1
 * along it: s0 and every T point past it. Stretches and room edges are cut
 * only where room-bounding walls end, a split (and frameWall) at any stem.
 */
export function pieceStarts(store: PlanStore, w: Wall, s0: number, s1: number): number[] {
  const tees = (store.teeStems(w.levelId).get(w.id) ?? []).map((t) => t.s);
  return [s0, ...tees.filter((s) => s > s0 + POINT_EPS && s < s1 - POINT_EPS)];
}

/**
 * The plate height trusses bear on: the highest top of a level's exterior
 * walls where they face outside (each piece's top where it starts, as a
 * wall split at its T's has it), or null with no exterior walls.
 */
export function exteriorWallTop(store: PlanStore, levelId: string): number | null {
  let top: number | null = null;
  for (const [id, list] of store.exteriorStretches(levelId)) {
    const w = store.wall(id);
    if (!w) continue;
    for (const x of list) for (const s of pieceStarts(store, w, x.s0, x.s1)) top = Math.max(top ?? -Infinity, wallTopAt(w, s));
  }
  return top;
}

/** A foundation, retaining or masonry wall: not stud-framed, but it carries joists (always a support). */
export function isStructuralUnframed(d: PlanData, w: Wall): boolean {
  if (isFramedWall(d, w)) return false;
  const kind = wallKindOf(w);
  const id = w.kind ?? 'wall';
  if (/foundation|retaining/i.test(id) || /foundation|retaining/i.test(kind.label)) return true;
  const type = wallTypeOf(d, w);
  if (type?.use === 'foundation') return true;
  if (kind.boundsRooms === false || kind.hostsOpenings === false) return false;
  if (/railing|fence|glass|curb/i.test(id)) return false;
  return w.thickness >= 4;
}

/** The stud layer (size, spacing and position across the wall) for a framed wall. */
export function wallStrip(d: PlanData, w: Wall, exterior: boolean, s: FramingSettings): WallStrip {
  const length = wallLength(w);
  const u = norm(sub(w.b, w.a));
  const n = perp(u);
  const type = wallTypeOf(d, w);
  let size: string | undefined;
  let spacing = s.studSpacing;
  let c = 0;
  let typed = false;
  if (type && type.layers.length) {
    const idx = Math.max(
      0,
      type.layers.findIndex((l) => l.role === 'framing') >= 0 ? type.layers.findIndex((l) => l.role === 'framing') : Math.min(type.main, type.layers.length - 1),
    );
    const layer = type.layers[idx];
    const total = type.layers.reduce((sum, l) => sum + l.thickness, 0);
    const before = type.layers.slice(0, idx).reduce((sum, l) => sum + l.thickness, 0);
    const after = total - before - layer.thickness;
    // Layers run exterior -> interior from the wall's left side unless reversed.
    c = total / 2 - ((w.reverseLayers ? after : before) + layer.thickness / 2);
    if (layer.stud && LUMBER[layer.stud] && !LUMBER[layer.stud].iJoist) size = layer.stud;
    if (layer.spacing && layer.spacing >= 4) spacing = layer.spacing;
    if (!size) size = layer.thickness >= 5 ? '2x6' : layer.thickness >= 3 ? '2x4' : '2x3';
    typed = true;
  }
  if (!size) {
    const pref = exterior ? s.exteriorStudSize : s.interiorStudSize;
    size = pref !== 'auto' && LUMBER[pref] ? pref : w.thickness >= 6 - 1e-6 ? '2x6' : '2x4';
  }
  return { wall: w, length, u, n, c, size, depth: lumber(size).depth, spacing, exterior, typed };
}

type EndKind = 'free' | 'inline' | 'tee' | 'through' | 'butt';

interface EndInfo {
  kind: EndKind;
  /** Framed extent at this end (distance from end a). */
  s: number;
  /** Tee: half depth of the stem's stud layer. */
  stemHalf?: number;
}

/** Distance along `w`'s centreline to where it meets the two faces of `o`'s stud layer. */
function faceHits(w: WallStrip, o: WallStrip): number[] {
  const out: number[] = [];
  for (const side of [-1, 1]) {
    const p = add(o.wall.a, scale(o.n, o.c + (side * o.depth) / 2));
    const x = lineIntersect(w.wall.a, w.u, p, o.u);
    if (x) out.push(dot(sub(x, w.wall.a), w.u));
  }
  return out;
}

/** Body direction of a wall leaving joint `j` (unit plan vector), or null if it doesn't end there. */
function bodyDir(st: WallStrip, j: Vec2): Vec2 | null {
  if (samePoint(st.wall.a, j)) return st.u;
  if (samePoint(st.wall.b, j)) return scale(st.u, -1);
  return null;
}

/** A framed wall leaving a joint: its stud layer and the way its body runs from there. */
interface Arm {
  st: WallStrip;
  dir: Vec2;
}

/** A T-junction along a framed wall: where other walls end on its middle. */
interface TeePoint {
  /** Along the wall from end a, and the point. */
  s: number;
  p: Vec2;
  /** The framed walls ending there (stems of other kinds only break the wall). */
  stems: WallStrip[];
}

/**
 * The T-junctions of a level's framed walls (store.teeStems): per wall id its
 * T points in order, and per wall end ("w3:a") the framed walls it ends on
 * the middle of.
 */
export interface WallTees {
  points: Map<string, TeePoint[]>;
  hosts: Map<string, WallStrip[]>;
}

/** The T-junctions among `strips` (a level's framed walls). */
export function wallTees(store: PlanStore, levelId: string, strips: WallStrip[]): WallTees {
  const byId = new Map(strips.map((st) => [st.wall.id, st]));
  const out: WallTees = { points: new Map(), hosts: new Map() };
  for (const [hostId, list] of store.teeStems(levelId)) {
    const host = byId.get(hostId);
    if (!host) continue;
    const pts: TeePoint[] = [];
    for (const t of list) {
      // Stems ending at one point (from both sides) make one joint.
      let tp = pts.find((q) => Math.abs(q.s - t.s) < POINT_EPS);
      if (!tp) pts.push((tp = { s: t.s, p: t.p, stems: [] }));
      const stem = byId.get(t.stemId);
      if (!stem) continue;
      if (!tp.stems.includes(stem)) tp.stems.push(stem);
      const key = `${t.stemId}:${t.stemEnd}`;
      const hosts = out.hosts.get(key) ?? [];
      if (!hosts.includes(host)) hosts.push(host);
      out.hosts.set(key, hosts);
    }
    out.points.set(hostId, pts.sort((m, n) => m.s - n.s));
  }
  return out;
}

type StripBuckets = Map<string, WallStrip[]>;

function buildStripBuckets(strips: WallStrip[]): StripBuckets {
  const buckets: StripBuckets = new Map();
  const add = (p: Vec2, st: WallStrip): void => {
    const key = `${Math.floor(p.x)},${Math.floor(p.y)}`;
    let list = buckets.get(key);
    if (!list) buckets.set(key, (list = []));
    list.push(st);
  };
  for (const st of strips) {
    add(st.wall.a, st);
    add(st.wall.b, st);
  }
  return buckets;
}

/** The framed walls leaving end `end` of `st`: those ending there and, both ways, any it ends on the middle of. */
function armsAtEnd(st: WallStrip, end: 'a' | 'b', strips: WallStrip[], tees: WallTees, buckets?: StripBuckets): Arm[] {
  const j = st.wall[end];
  const arms: Arm[] = [];
  if (buckets) {
    const seen = new Set<WallStrip>();
    const gx = Math.floor(j.x);
    const gy = Math.floor(j.y);
    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -1; dy <= 1; dy++) {
        const list = buckets.get(`${gx + dx},${gy + dy}`);
        if (!list) continue;
        for (const o of list) {
          if (seen.has(o)) continue;
          seen.add(o);
          const dir = bodyDir(o, j);
          if (dir) arms.push({ st: o, dir });
        }
      }
    }
  } else {
    for (const o of strips) {
      const dir = bodyDir(o, j);
      if (dir) arms.push({ st: o, dir });
    }
  }
  for (const h of tees.hosts.get(`${st.wall.id}:${end}`) ?? []) arms.push({ st: h, dir: h.u }, { st: h, dir: scale(h.u, -1) });
  return arms;
}

/**
 * How a framed piece of `st` ends at the joint `atJ` along it, given the
 * arms leaving the joint, `mine` (the piece's own) among them.
 */
function analyseEnd(st: WallStrip, atJ: number, mine: Arm, arms: Arm[]): EndInfo {
  // The piece runs on from here toward b (its start) or back toward a (its end).
  const outward = dot(mine.dir, st.u) > 0 ? -1 : 1;
  const others = arms.filter((o) => o !== mine);
  if (!others.length) return { kind: 'free', s: atJ };
  const isPartner = (o: Arm): boolean => dot(o.dir, mine.dir) < -0.998;
  const partner = others.find(isPartner);
  if (partner) {
    const stems = others.filter((o) => o !== partner);
    if (!stems.length) return { kind: 'inline', s: atJ };
    return { kind: 'tee', s: atJ, stemHalf: Math.max(...stems.map((o) => o.st.depth / 2)) };
  }
  // A collinear pair among the others (a wall running through, or two pieces of one): this wall is the stem of a T.
  for (const o of others) {
    const twin = others.find((q) => q !== o && dot(q.dir, o.dir) < -0.998);
    if (twin) {
      const hits = faceHits(st, o.st);
      if (!hits.length) return { kind: 'butt', s: atJ };
      // Near face: the hit closest to the wall's body.
      const near = outward > 0 ? Math.min(...hits) : Math.max(...hits);
      return { kind: 'butt', s: near };
    }
  }
  // A corner: the most horizontal wall frames through, the others butt into it.
  const all = [st, ...others.map((o) => o.st)];
  const through = all.reduce((best, o) => {
    const bx = Math.abs(best.u.x);
    const ox = Math.abs(o.u.x);
    if (ox > bx + 1e-6) return o;
    if (Math.abs(ox - bx) <= 1e-6 && o.wall.id < best.wall.id) return o;
    return best;
  });
  if (through === st) {
    let s = atJ;
    for (const { st: o } of others) {
      const hits = faceHits(st, o);
      if (!hits.length) continue;
      const far = outward > 0 ? Math.max(...hits) : Math.min(...hits);
      // Ignore runaway intersections at very shallow angles.
      if (Math.abs(far - atJ) < st.depth * 4 + o.depth * 4) s = outward > 0 ? Math.max(s, far) : Math.min(s, far);
    }
    return { kind: 'through', s };
  }
  const hits = faceHits(st, through);
  if (!hits.length) return { kind: 'butt', s: atJ };
  const near = outward > 0 ? Math.min(...hits) : Math.max(...hits);
  if (Math.abs(near - atJ) > st.depth * 4 + through.depth * 4) return { kind: 'butt', s: atJ };
  return { kind: 'butt', s: near };
}

/** Height of a top profile at s (linear between points, flat beyond the ends). */
export function profileAt(profile: { s: number; y: number }[], s: number): number {
  if (s <= profile[0].s) return profile[0].y;
  for (let i = 1; i < profile.length; i++) {
    const p = profile[i - 1];
    const q = profile[i];
    if (s <= q.s) return q.s - p.s < 1e-9 ? q.y : p.y + ((q.y - p.y) * (s - p.s)) / (q.s - p.s);
  }
  return profile[profile.length - 1].y;
}

interface RoughOpening {
  o: Opening;
  ro0: number;
  ro1: number;
  /** Absolute heights of the rough head and (windows) the top of the rough sill. */
  head: number;
  sill: number | null;
  jacks: number;
  /** Header span (outer faces of the jacks). */
  hs0: number;
  hs1: number;
}

export interface WallFramingOptions {
  settings: FramingSettings;
  /** Top profile of a wall (gable ends under roofs), or null for flat. */
  profile?: (w: Wall) => TopProfile;
}

/** All wall framing on a level. */
export function frameWalls(store: PlanStore, levelId: string, opts: WallFramingOptions): Member[] {
  const d = store.data;
  const level = store.level(levelId);
  if (!level) return [];
  const exterior = new Set(store.exteriorWalls(levelId).map((w) => w.id));
  const walls = store.wallsOn(levelId).filter((w) => isFramedWall(d, w));
  const strips = walls.map((w) => wallStrip(d, w, exterior.has(w.id), opts.settings));
  const tees = wallTees(store, levelId, strips);
  const buckets = buildStripBuckets(strips);
  const openingsByWall = new Map<string, Opening[]>();
  for (const o of d.openings) {
    let list = openingsByWall.get(o.wallId);
    if (!list) openingsByWall.set(o.wallId, (list = []));
    list.push(o);
  }
  const out: Member[] = [];
  for (const st of strips) {
    try {
      out.push(...frameWall(store, st, strips, level.elevation, opts, tees, buckets, openingsByWall.get(st.wall.id) ?? []));
    } catch (err) {
      console.error('Framing a wall failed', err);
    }
  }
  return out;
}

/**
 * Framing for one wall (its stud layer `st`) given every framed wall on its
 * level. Chief keeps a wall whole where other walls end on its middle (a T);
 * such a wall is framed in pieces between its T points, each as the piece
 * of a wall split there is framed: T backing studs either side of a framed
 * stem (unless Wall Intersections are Reduced Stud), plates and the stud
 * layout starting again, and blocking where that stretch is exterior or
 * interior. So a plan frames the same whether its walls are whole or split
 * at their T's, and the stems butt into the near face of the wall they
 * meet.
 */
export function frameWall(
  store: PlanStore,
  st: WallStrip,
  strips: WallStrip[],
  elev: number,
  opts: WallFramingOptions,
  tees: WallTees = wallTees(store, st.wall.levelId, strips),
  buckets?: StripBuckets,
  wallOpenings?: Opening[],
): Member[] {
  const w = st.wall;
  const flatTop = elev + w.height;
  let profile = opts.profile?.(w) ?? null;
  if (profile && (profile.length === 0 || profile.every((p) => Math.abs(p.y - flatTop) < 0.5))) profile = null;
  if (profile) profile = [...profile].sort((p, q) => p.s - q.s);
  const openings = (wallOpenings ? [...wallOpenings] : store.data.openings.filter((o) => o.wallId === w.id)).sort((p, q) => p.offset - q.offset);
  const exterior = store.exteriorStretches(w.levelId).get(w.id) ?? [];
  const own = (arms: Arm[]): Arm => arms.find((o) => o.st === st)!;
  const atA = armsAtEnd(st, 'a', strips, tees, buckets);
  const atB = armsAtEnd(st, 'b', strips, tees, buckets);
  // At a T point the wall leaves both ways (back toward a and on toward b).
  const points = (tees.points.get(w.id) ?? []).map((tp) => {
    const back: Arm = { st, dir: scale(st.u, -1) };
    const on: Arm = { st, dir: st.u };
    const arms: Arm[] = [back, on];
    for (const o of tp.stems) {
      const dir = bodyDir(o, tp.p);
      if (dir) arms.push({ st: o, dir });
    }
    return { s: tp.s, arms, back, on };
  });
  const members: Member[] = [];
  let start = analyseEnd(st, 0, own(atA), atA);
  let p0 = 0;
  for (let i = 0; i <= points.length; i++) {
    const tp = points[i];
    const p1 = tp ? tp.s : st.length;
    const end = tp ? analyseEnd(st, tp.s, tp.back, tp.arms) : analyseEnd(st, st.length, own(atB), atB);
    const mid = (p0 + p1) / 2;
    members.push(
      ...framePiece(st, {
        endA: start,
        endB: end,
        // Each opening is framed in the piece its centre is in.
        openings: openings.filter((o) => (i === 0 || o.offset >= p0) && (!tp || o.offset < p1)),
        exterior: exterior.some((x) => x.s0 - 0.01 <= mid && mid <= x.s1 + 0.01),
        height: wallTopAt(w, p0),
      }, elev, profile, opts),
    );
    if (tp) {
      start = analyseEnd(st, tp.s, tp.on, tp.arms);
      p0 = tp.s;
    }
  }
  return members;
}

/** A piece of a wall between its ends and T points, framed as the piece of a wall split there. */
interface Piece {
  endA: EndInfo;
  endB: EndInfo;
  /** The openings whose centres are in it. */
  openings: Opening[];
  /** Its stretch faces outside (automatic blocking for exterior walls). */
  exterior: boolean;
  /** The wall's height where the piece starts (a raked wall's split piece is that tall). */
  height: number;
}

/**
 * Framing for a piece of a wall (distances along the whole wall): its
 * openings, end studs, studs on centre from its start, blocking and plates.
 */
function framePiece(st: WallStrip, piece: Piece, elev: number, profile: { s: number; y: number }[] | null, opts: WallFramingOptions): Member[] {
  const s = opts.settings;
  const w = st.wall;
  const { endA, endB, openings, exterior, height } = piece;
  const sA = endA.s;
  const sB = endB.s;
  if (sB - sA < 3) return [];
  const members: Member[] = [];
  const ref = { type: 'wall', id: w.id };
  const owner = `wall:${w.id}`;
  const levelId = w.levelId;
  const D = st.depth;
  const nb = s.bottomPlates;
  const nt = s.topPlates;
  const plateT = 1.5;
  const flatTop = elev + height;
  const topAt = (x: number): number => (profile ? profileAt(profile, x) : flatTop);
  const slopeAt = (x: number): number => {
    if (!profile) return 0;
    const e = 0.5;
    return (topAt(x + e) - topAt(x - e)) / (2 * e);
  };
  const cosAt = (x: number): number => 1 / Math.sqrt(1 + slopeAt(x) ** 2);
  /** Bottom of the top plates at s. */
  const plateBottom = (x: number): number => topAt(x) - (nt * plateT) / cosAt(x);
  const studTop = (x: number): number => Math.min(plateBottom(x - 0.75), plateBottom(x + 0.75));
  const plateTop = elev + nb * plateT;
  const P = (x: number, off = 0): Vec2 => add(add(w.a, scale(st.u, x)), scale(st.n, st.c + off));
  const nDir = dir3(st.n);

  const vertical = (role: Member['role'], x: number, y0: number, y1: number, r = ref): void => {
    if (y1 - y0 < 1) return;
    const p = P(x);
    members.push({
      role,
      group: 'wall',
      size: st.size,
      a: at3(p, y0),
      b: at3(p, y1),
      width: 1.5,
      depth: D,
      depthDir: nDir,
      levelId,
      planLevelId: levelId,
      ref: r,
      owner,
      studFor: height,
    });
  };
  /** A horizontal member along the wall from x0 to x1 with its top at `top` (or following the profile). */
  const horizontal = (role: Member['role'], x0: number, x1: number, yTop: number, depth: number, width: number, off: number, size: string, r = ref, label?: string): void => {
    if (x1 - x0 < 0.5 || depth < 0.25) return;
    members.push({
      role,
      group: 'wall',
      size,
      a: at3(P(x0, off), yTop - depth / 2),
      b: at3(P(x1, off), yTop - depth / 2),
      width,
      depth,
      depthDir: UP,
      levelId,
      planLevelId: levelId,
      ref: r,
      owner,
      label,
    });
  };

  // --- openings ---------------------------------------------------------
  const ros: RoughOpening[] = openings.map((o) => {
    const isDoor = o.kind === 'door' || (o.kind === 'opening' && o.sill < 1);
    // The opening's Rough Opening and Framing panels (clearance gaps, trimmers).
    const rough = roughOpening(o);
    const gap = rough.side;
    const ro0 = o.offset - o.width / 2 - gap;
    const ro1 = o.offset + o.width / 2 + gap;
    const jacks = rough.trimmers;
    return {
      o,
      ro0,
      ro1,
      head: elev + o.sill + o.height + rough.top,
      sill: isDoor ? null : elev + o.sill - rough.bottom,
      jacks,
      hs0: ro0 - jacks * 1.5,
      hs1: ro1 + jacks * 1.5,
    };
  });

  // Occupied stretches of full-height verticals (centres), to avoid doubling up.
  const occupied: number[] = [];
  const free = (x: number): boolean => x - 0.75 >= sA - 0.01 && x + 0.75 <= sB + 0.01 && occupied.every((c) => Math.abs(c - x) >= 1.49);
  const place = (role: Member['role'], x: number, y0: number, top: (x: number) => number, r = ref): boolean => {
    if (!free(x)) return false;
    occupied.push(x);
    vertical(role, x, y0, top(x), r);
    return true;
  };

  for (const ro of ros) {
    const oref = { type: 'opening', id: ro.o.id };
    const head = Math.min(ro.head, studTop(ro.hs0), studTop(ro.hs1));
    for (let k = 0; k < ro.jacks; k++) {
      place('jack', ro.ro0 - 0.75 - 1.5 * k, plateTop, () => head, oref);
      place('jack', ro.ro1 + 0.75 + 1.5 * k, plateTop, () => head, oref);
    }
  }
  for (const ro of ros) {
    const oref = { type: 'opening', id: ro.o.id };
    for (let k = 0; k < roughOpening(ro.o).kings; k++) {
      place('king', ro.hs0 - 0.75 - 1.5 * k, plateTop, studTop, oref);
      place('king', ro.hs1 + 0.75 + 1.5 * k, plateTop, studTop, oref);
    }
  }

  // --- ends: corners, T backing, free ends ------------------------------
  const endStuds = (info: EndInfo, dirIn: number): void => {
    const e = info.s;
    switch (info.kind) {
      case 'free':
      case 'butt':
        place('end-stud', e + dirIn * 0.75, plateTop, studTop);
        break;
      case 'through':
        // Standard corners: three studs (two here, the butting wall's end stud); Reduced Stud: two.
        place('corner-stud', e + dirIn * 0.75, plateTop, studTop);
        if (s.wallCorners !== 'reduced') place('corner-stud', e + dirIn * 2.25, plateTop, studTop);
        break;
      case 'tee':
        if (s.wallIntersections !== 'reduced') place('corner-stud', e + dirIn * ((info.stemHalf ?? 1.75) + 0.75), plateTop, studTop);
        break;
      case 'inline':
        break;
    }
  };
  endStuds(endA, 1);
  endStuds(endB, -1);

  // --- studs on centre, cripples inside opening spans ---------------------
  const inSpan = (x: number): RoughOpening | undefined => ros.find((ro) => x > ro.hs0 - 1.5 - 0.75 && x < ro.hs1 + 1.5 + 0.75);
  const layout: number[] = [];
  for (let x = sA + st.spacing; x < sB - 0.75; x += st.spacing) layout.push(x);
  for (const x of layout) {
    if (inSpan(x)) continue;
    place('stud', x, plateTop, studTop);
  }
  for (const ro of ros) {
    const oref = { type: 'opening', id: ro.o.id };
    const spanTop = Math.min(studTop(ro.hs0), studTop(ro.hs1));
    // Header: built up from plies at the faces of the stud layer.
    const size = roughOpening(ro.o).headerSize ?? headerSize(ro.o.width, s.headerTable);
    const nominal = lumber(size).depth;
    const room = spanTop - Math.min(ro.head, spanTop);
    const fill = room <= nominal + 1.5;
    const depth = fill ? room : nominal;
    const plies = Math.max(1, Math.min(s.headerPlies, Math.floor(D / 1.5 + 1e-6)));
    const headTop = Math.min(ro.head, spanTop) + depth;
    if (depth >= 0.5) {
      for (let k = 0; k < plies; k++) {
        const off = plies === 1 ? 0 : -(D / 2 - 0.75) + (k * (D - 1.5)) / (plies - 1);
        horizontal('header', ro.hs0, ro.hs1, headTop, depth, 1.5, off, size, oref, k === 0 ? `${headerLabel(plies, size)} HDR` : undefined);
        members[members.length - 1].plies = plies;
      }
    }
    // Cripples above the header, on the stud layout.
    for (const x of layout) {
      if (x - 0.75 < ro.hs0 - 0.01 || x + 0.75 > ro.hs1 + 0.01) continue;
      const top = studTop(x);
      if (top - headTop >= 1.5) vertical('cripple', x, headTop, top, oref);
    }
    // Rough sill and cripples below it (windows).
    if (ro.sill !== null && ro.sill - plateTop > 1.5) {
      horizontal('rough-sill', ro.ro0, ro.ro1, ro.sill, 1.5, D, 0, st.size, oref);
      const sillBottom = ro.sill - 1.5;
      const xs: number[] = [];
      for (const x of [ro.ro0 + 0.75, ...layout.filter((x) => x - 0.75 > ro.ro0 + 0.5 && x + 0.75 < ro.ro1 - 0.5), ro.ro1 - 0.75]) {
        if (xs.every((q) => Math.abs(q - x) >= 1.49)) xs.push(x);
      }
      if (sillBottom - plateTop >= 1.5) for (const x of xs) vertical('cripple', x, plateTop, sillBottom, oref);
    }
  }

  // --- automatic blocking half-way up the wall (Chief: Wall panel, Include Automatic Blocking) ---
  if (exterior ? s.wallBlockingExt : s.wallBlockingInt) {
    const mid = elev + height / 2;
    const xs = [...occupied].sort((p, q) => p - q);
    for (let i = 0; i + 1 < xs.length; i++) {
      const x0 = xs[i] + 0.75;
      const x1 = xs[i + 1] - 0.75;
      if (x1 - x0 < 1) continue;
      const c = (x0 + x1) / 2;
      if (ros.some((ro) => c > ro.hs0 - 1.5 && c < ro.hs1 + 1.5)) continue;
      // Staggered so each block can be end-nailed.
      horizontal('blocking', x0, x1, mid + 0.75 + (i % 2 ? 0.75 : -0.75), 1.5, D, 0, st.size);
    }
  }

  // --- plates --------------------------------------------------------------
  const doors = ros.filter((ro) => ro.sill === null).map((ro) => [Math.max(sA, ro.ro0), Math.min(sB, ro.ro1)] as [number, number]);
  let pieces: [number, number][] = [[sA, sB]];
  for (const [c0, c1] of doors) {
    pieces = pieces.flatMap(([p0, p1]): [number, number][] => {
      if (c1 <= p0 || c0 >= p1) return [[p0, p1]];
      const r: [number, number][] = [];
      if (c0 - p0 > 0.5) r.push([p0, c0]);
      if (p1 - c1 > 0.5) r.push([c1, p1]);
      return r;
    });
  }
  for (const [p0, p1] of pieces) {
    for (let k = 0; k < nb; k++) horizontal('bottom-plate', p0, p1, elev + (k + 1) * plateT, plateT, D, 0, st.size);
  }
  // Top plates follow the top profile in straight pieces between its bends.
  const breaks = [sA, ...(profile ?? []).map((p) => p.s).filter((x) => x > sA + 0.5 && x < sB - 0.5), sB];
  for (let i = 0; i + 1 < breaks.length; i++) {
    const x0 = breaks[i];
    const x1 = breaks[i + 1];
    const y0 = topAt(x0 + 1e-3);
    const y1 = topAt(x1 - 1e-3);
    const sloped = Math.abs(y1 - y0) > 0.05;
    const axis = norm3({ x: st.u.x * (x1 - x0), y: y1 - y0, z: st.u.y * (x1 - x0) });
    const depthDir = sloped ? norm3({ x: -axis.y * st.u.x, y: Math.hypot(axis.x, axis.z), z: -axis.y * st.u.y }) : UP;
    const cos = Math.hypot(axis.x, axis.z);
    for (let k = 0; k < nt; k++) {
      const drop = ((k + 0.5) * plateT) / Math.max(cos, 0.2);
      members.push({
        role: 'top-plate',
        group: 'wall',
        size: st.size,
        a: at3(P(x0), y0 - drop),
        b: at3(P(x1), y1 - drop),
        width: D,
        depth: plateT,
        depthDir,
        plumb: sloped,
        levelId,
        planLevelId: levelId,
        ref,
        owner,
      });
    }
  }
  return members;
}
