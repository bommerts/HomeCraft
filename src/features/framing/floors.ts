// Floor and ceiling framing. Joists are laid out per bay — each room of the
// level below (the walls they bear on), kept under the floor above; or each
// room of the floor itself where nothing is below — spanning the bay's short
// direction on centre, from the rim joists at exterior walls to the centre of
// interior walls (where the neighbouring bay's joists meet them); exterior
// edges along the joists get an end joist flush with the wall framing. Floors
// also get rim joists, blocking at mid-span, trimmers and headers around floor
// holes (stairwells) and a subfloor outline. Ceiling joists sit on the top
// plates of rooms with nothing above them (and no roof trusses).

import { add, dot, labelPoint, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, PlanStore, Room } from '../../core/model';
import { roomKind } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { autoJoistSize, LUMBER, lumber } from './lumber';
import { at3, UP, type DirectionNote, type Member, type MemberGroup, type MemberRole, type Platform } from './members';
import { ccw, clipLine, intersectIntervals, offsetEdges, orientedBox, outwardNormal, subtractIntervals, layoutPositions, type Interval } from './poly';
import type { FramingSettings } from './settings';
import { isFramedWall, wallStrip } from './walls';

export const SUBFLOOR = 0.75;

/** Joist size for a level's floor structure. */
export function floorJoistSize(s: FramingSettings, level: Level): string {
  return s.joistSize !== 'auto' && LUMBER[s.joistSize] ? s.joistSize : autoJoistSize(level.floorThickness, SUBFLOOR);
}

/** Does this level's floor get a framed platform? */
export function hasFloorFraming(store: PlanStore, level: Level, s: FramingSettings): boolean {
  if (store.levelBelow(level.id)) return true;
  if (s.frameFirstFloor === 'yes') return true;
  if (s.frameFirstFloor === 'no') return false;
  // Lowest level: framed over a crawlspace when finished grade is below the floor structure.
  return level.kind === 'floor' && gradeOf(store.data.settings) < level.elevation - level.floorThickness + 0.5;
}

/** Distance from a wall's centreline to the outer face of its stud layer, toward `out`. */
function framingOuter(store: PlanStore, wallId: string, out: Vec2, exterior: Set<string>, s: FramingSettings): number | null {
  const w = store.wall(wallId);
  if (!w) return null;
  if (!isFramedWall(store.data, w)) return w.thickness / 2;
  const st = wallStrip(store.data, w, exterior.has(w.id), s);
  return dot(st.n, out) * st.c + st.depth / 2;
}

interface PlatformInput {
  store: PlanStore;
  level: Level;
  room: Room;
  settings: FramingSettings;
  size: string;
  spacing: number;
  /** Bottom and top of the joists. */
  y0: number;
  y1: number;
  role: MemberRole;
  group: MemberGroup;
  planLevelId: string;
  rims: boolean;
  blocking: boolean;
  holes: Vec2[][];
  exterior: Set<string>;
  /** Polygons the joists must stay inside (the floor above when bays come from the level below). */
  clip?: Vec2[][];
  /** Room the members select in 3D (default: `room`). */
  refId?: string;
}

interface PlatformResult {
  members: Member[];
  note: DirectionNote | null;
  outline: Vec2[];
}

/** A room's centreline polygon (positive area) with, per edge, whether it is an exterior wall and the offset of that wall's framing outer face. */
function roomEdges(store: PlanStore, room: Room, exterior: Set<string>, s: FramingSettings): { poly: Vec2[]; outs: Vec2[]; ext: boolean[]; fo: number[] } {
  const center = room.center;
  const poly = ccw(center);
  const reversed = poly !== center;
  // Edge i runs poly[i] -> poly[i+1] and lies on wall room.wallIds[i]. After
  // reversing the vertex order it was edge (n - 2 - i) of the original.
  const n = poly.length;
  const edgeWall = (i: number): string | undefined => room.wallIds[reversed ? (n - 2 - i + 2 * n) % n : i];
  const outs = poly.map((_, i) => outwardNormal(poly, i));
  const ext = poly.map((_, i) => {
    const id = edgeWall(i);
    return !!id && exterior.has(id);
  });
  const fo = poly.map((_, i) => {
    const id = edgeWall(i);
    if (!id || !ext[i]) return 0;
    return framingOuter(store, id, outs[i], exterior, s) ?? 0;
  });
  return { poly, outs, ext, fo };
}

/** A room's floor outline: its centreline polygon pushed out to the framing's outer face at exterior walls. */
export function roomOutline(store: PlanStore, room: Room, exterior: Set<string>, s: FramingSettings): Vec2[] {
  const { poly, ext, fo } = roomEdges(store, room, exterior, s);
  return offsetEdges(
    poly,
    poly.map((_, i) => (ext[i] ? fo[i] : 0)),
  );
}

/** Joists (and rims, blocking, hole framing) for one room's platform. */
export function frameRoomPlatform(inp: PlatformInput): PlatformResult {
  const { store, room, size, spacing, y0, y1, role, group } = inp;
  const { poly, outs, ext, fo } = roomEdges(store, room, inp.exterior, inp.settings);
  const n = poly.length;
  const lum = lumber(size);
  const box = orientedBox(poly);
  // Joists run along the short side of the room (across `along`).
  const joistDir = box.across;
  const spanAxis = box.along;
  const parallel = (i: number): boolean => Math.abs(dot(outs[i], joistDir)) < 0.5;
  const rimW = inp.rims ? 1.5 : 0;
  // Where joists end: rim inner face (exterior edges they run into), framing outer face
  // (exterior edges along them, so the end joist is the band), wall centre (interior walls).
  const joistPoly = offsetEdges(
    poly,
    poly.map((_, i) => (ext[i] ? (parallel(i) ? fo[i] : fo[i] - rimW) : 0)),
  );
  const outline = offsetEdges(
    poly,
    poly.map((_, i) => (ext[i] ? fo[i] : 0)),
  );
  const members: Member[] = [];
  // Like Chief Architect, a floor platform belongs to the level below it (its "ceiling"), so viewing
  // that level without the levels above shows the floor system on top of its walls.
  const levelId = inp.planLevelId;
  const ref = { type: 'room', id: inp.refId ?? room.id };
  const yc = (y0 + y1) / 2;
  const depth = y1 - y0;
  const push = (r: MemberRole, a: Vec2, b: Vec2, w = lum.width, sz = size): void => {
    if (Math.hypot(b.x - a.x, b.y - a.y) < 0.75) return;
    members.push({
      role: r,
      group,
      size: sz,
      a: at3(a, yc),
      b: at3(b, yc),
      width: w,
      depth,
      depthDir: UP,
      levelId,
      planLevelId: inp.planLevelId,
      ref,
    });
  };

  // Joist lines across the room: positions along spanAxis.
  let lo = Infinity;
  let hi = -Infinity;
  for (const p of joistPoly) {
    const t = dot(p, spanAxis);
    lo = Math.min(lo, t);
    hi = Math.max(hi, t);
  }
  // Tail joists stop at the doubled headers around each hole (3" outside it).
  const cutHoles = inp.holes.map((h) => offsetEdges(ccw(h), h.map(() => 3)));
  const holeCut = (origin: Vec2): { t0: number; t1: number }[] =>
    cutHoles.flatMap((h) => clipLine(origin, joistDir, h).map((iv) => ({ t0: iv.t0 - 0.01, t1: iv.t1 + 0.01 })));
  // Holes in this platform (stairwells) and the doubled trimmers beside them.
  const holes = inp.holes.filter((h) => h.some((q) => pointInPolygon(q, joistPoly)) || joistPoly.some((q) => pointInPolygon(q, h)));
  const trimmers: number[] = [];
  for (const h of holes) {
    const hp = ccw(h);
    for (let i = 0; i < hp.length; i++) {
      const p = hp[i];
      const q = hp[(i + 1) % hp.length];
      const len = Math.hypot(q.x - p.x, q.y - p.y);
      if (len < 6 || Math.abs(dot(scale(sub(q, p), 1 / len), joistDir)) <= 0.7) continue;
      const out = outwardNormal(hp, i);
      for (const k of [0, 1]) trimmers.push(dot(add(p, scale(out, 0.75 + k * 1.5)), spanAxis));
    }
  }
  /** Keep the parts of a line's intervals that lie under the floor above (when clipping). */
  const clipped = (origin: Vec2, dir: Vec2, ivs: Interval[]): Interval[] =>
    inp.clip ? intersectIntervals(ivs, inp.clip.flatMap((c) => clipLine(origin, dir, c))) : ivs;
  const joists: { at: number; iv: Interval; origin: Vec2 }[] = [];
  for (const t of layoutPositions(lo, hi, spacing, lum.width)) {
    if (trimmers.some((x) => Math.abs(x - t) < lum.width + 0.25)) continue;
    const origin = scale(spanAxis, t);
    const ivs = clipped(origin, joistDir, subtractIntervals(clipLine(origin, joistDir, joistPoly), holeCut(origin)));
    for (const iv of ivs) {
      if (iv.t1 - iv.t0 < 6) continue;
      joists.push({ at: t, iv, origin });
      push(role, add(origin, scale(joistDir, iv.t0)), add(origin, scale(joistDir, iv.t1)));
    }
  }

  // Rim joists along exterior edges the joists run into; they run through to
  // the outer corner where the neighbouring edge is exterior, else to the wall centre.
  if (inp.rims) {
    for (let i = 0; i < n; i++) {
      if (!ext[i] || parallel(i)) continue;
      const p = poly[i];
      const q = poly[(i + 1) % n];
      const dir = scale(sub(q, p), 1 / Math.hypot(q.x - p.x, q.y - p.y));
      const base = add(p, scale(outs[i], fo[i] - 0.75));
      const endAt = (j: number): number => {
        const off = ext[j] ? fo[j] : 0;
        const linePt = add(poly[j], scale(outs[j], off));
        const ej = sub(poly[(j + 1) % n], poly[j]);
        const den = dir.x * ej.y - dir.y * ej.x;
        if (Math.abs(den) < 1e-9) return dot(sub(linePt, base), dir);
        const w0 = sub(linePt, base);
        return (w0.x * ej.y - w0.y * ej.x) / den;
      };
      const t0 = endAt((i - 1 + n) % n);
      const t1 = endAt((i + 1) % n);
      // Only where there is floor above.
      for (const iv of clipped(base, dir, [{ t0, t1, e0: -1, e1: -1 }])) {
        if (iv.t1 - iv.t0 > 1) push('rim-joist', add(base, scale(dir, iv.t0)), add(base, scale(dir, iv.t1)), 1.5);
      }
    }
  }

  // Blocking at mid-span between neighbouring joists.
  let tMin = Infinity;
  let tMax = -Infinity;
  for (const p of joistPoly) {
    const t = dot(p, joistDir);
    tMin = Math.min(tMin, t);
    tMax = Math.max(tMax, t);
  }
  const span = tMax - tMin;
  if (inp.blocking && span > 96) {
    const mid = (tMin + tMax) / 2;
    const at = joists.filter((j) => j.iv.t0 < mid - 1 && j.iv.t1 > mid + 1).sort((a, b) => a.at - b.at);
    for (let k = 0; k + 1 < at.length; k++) {
      const a = at[k];
      const b = at[k + 1];
      const gap = b.at - a.at - lum.width;
      if (gap < 2 || b.at - a.at > spacing * 1.6) continue;
      // Stagger blocks by 1 1/2" so they can be end-nailed.
      const tt = mid + (k % 2 ? 0.75 : -0.75);
      const pa = add(scale(spanAxis, a.at + lum.width / 2), scale(joistDir, tt));
      const pb = add(scale(spanAxis, b.at - lum.width / 2), scale(joistDir, tt));
      // Blocking runs across the joists; its thickness lies along them.
      push('blocking', pa, pb, 1.5);
    }
  }

  // Floor holes (stairwells): doubled full-length trimmers beside the hole, doubled headers across it.
  for (const t of trimmers) {
    const o2 = scale(spanAxis, t);
    for (const iv of clipped(o2, joistDir, clipLine(o2, joistDir, joistPoly))) push('trimmer-joist', add(o2, scale(joistDir, iv.t0)), add(o2, scale(joistDir, iv.t1)));
  }
  for (const h of holes) {
    const hp = ccw(h);
    for (let i = 0; i < hp.length; i++) {
      const p = hp[i];
      const q = hp[(i + 1) % hp.length];
      const len = Math.hypot(q.x - p.x, q.y - p.y);
      if (len < 6) continue;
      const dir = scale(sub(q, p), 1 / len);
      if (Math.abs(dot(dir, joistDir)) > 0.7) continue;
      const out = outwardNormal(hp, i);
      for (const k of [0, 1]) {
        const off = scale(out, 0.75 + k * 1.5);
        push('hole-header', add(add(p, off), scale(dir, -0.01)), add(add(q, off), scale(dir, 0.01)));
      }
    }
  }

  // Direction note at the room's label point.
  let note: DirectionNote | null = null;
  if (joists.length) {
    // Beside the room's name tag: a quarter of the way along the room when it is big enough.
    let at = labelPoint(room.inner);
    const along = hi - lo;
    if (along > 120) {
      const shifted = add(at, scale(spanAxis, along / 4));
      const alt = add(at, scale(spanAxis, -along / 4));
      if (pointInPolygon(shifted, room.inner)) at = shifted;
      else if (pointInPolygon(alt, room.inner)) at = alt;
    }
    const label = group === 'ceiling' ? `${lum.label} CJ @ ${spacing}" O.C.` : `${lum.label} @ ${spacing}" O.C.`;
    note = { planLevelId: inp.planLevelId, at, dir: joistDir, length: Math.min(span * 0.6, 120), label, kind: group === 'ceiling' ? 'ceiling' : 'floor' };
  }
  return { members, note, outline };
}

export interface FloorFramingResult {
  members: Member[];
  notes: DirectionNote[];
  platforms: Platform[];
}

/** Floor platforms of every framed level and ceiling joists under unfloored space. */
export function frameFloorsAndCeilings(
  store: PlanStore,
  s: FramingSettings,
  opts: { holes?: (level: Level) => Vec2[][]; trussCovered?: (level: Level, p: Vec2) => boolean } = {},
): FloorFramingResult {
  const out: FloorFramingResult = { members: [], notes: [], platforms: [] };
  const levels = store.data.levels;
  for (const level of levels) {
    const below = store.levelBelow(level.id);
    const exterior = new Set(store.exteriorWalls(level.id).map((w) => w.id));
    // ---- floor platform of this level
    if (hasFloorFraming(store, level, s)) {
      const size = floorJoistSize(s, level);
      const lum = lumber(size);
      const top = level.elevation - SUBFLOOR;
      const holes = opts.holes?.(level) ?? [];
      const planLevelId = below?.id ?? level.id;
      const floored = store.rooms(level.id).filter((room) => {
        const kind = roomKind(room);
        if (kind === 'open-below' || kind === 'exterior') return false;
        // Garages and porches on the lowest level sit on slabs.
        return !!below || (kind !== 'garage' && kind !== 'porch');
      });
      const outlines = floored.map((room) => roomOutline(store, room, exterior, s));
      for (const outline of outlines) {
        out.platforms.push({ levelId: level.id, planLevelId, y: level.elevation, outline, area: Math.abs(areaOf(outline)) });
      }
      // Joists bear on the walls below: lay them out per room of the level below
      // (kept under this floor), and per room of this floor where nothing is below.
      const bays: { room: Room; exterior: Set<string>; clip?: Vec2[][]; refId: string }[] = [];
      if (below) {
        const belowExterior = new Set(store.exteriorWalls(below.id).map((w) => w.id));
        for (const r of store.rooms(below.id)) {
          const p = labelPoint(r.inner);
          const over = floored.find((u) => pointInPolygon(p, u.center));
          if (over) bays.push({ room: r, exterior: belowExterior, clip: outlines, refId: over.id });
        }
      }
      for (const room of floored) {
        const p = labelPoint(room.inner);
        const supported = below && store.rooms(below.id).some((r) => pointInPolygon(p, r.center) && bays.some((b) => b.room === r));
        if (!supported) bays.push({ room, exterior, refId: room.id });
      }
      for (const bay of bays) {
        try {
          const r = frameRoomPlatform({
            store,
            level,
            room: bay.room,
            settings: s,
            size,
            spacing: s.joistSpacing,
            y0: top - lum.depth,
            y1: top,
            role: 'floor-joist',
            group: 'floor',
            planLevelId,
            rims: s.rimJoists,
            blocking: s.midspanBlocking,
            holes,
            exterior: bay.exterior,
            clip: bay.clip,
            refId: bay.refId,
          });
          out.members.push(...r.members);
          if (r.note) out.notes.push(r.note);
        } catch (err) {
          console.error('Framing a floor platform failed', err);
        }
      }
    }
    // ---- ceiling joists of rooms with nothing above
    const above = store.levelAbove(level.id);
    const roomsAbove = above ? store.rooms(above.id).filter((r) => roomKind(r) !== 'open-below') : [];
    const cSize = s.ceilingJoistSize;
    const cl = lumber(cSize);
    for (const room of store.rooms(level.id)) {
      const kind = roomKind(room);
      if (kind === 'exterior' || kind === 'attic' || kind === 'open-below') continue;
      const p = labelPoint(room.inner);
      if (roomsAbove.some((r) => pointInPolygon(p, r.center))) continue;
      if (opts.trussCovered?.(level, p)) continue;
      const heights = room.wallIds.map((id) => store.wall(id)?.height).filter((h): h is number => typeof h === 'number');
      const ceiling = level.elevation + (heights.length ? Math.min(...heights) : level.height);
      try {
        const r = frameRoomPlatform({
          store,
          level,
          room,
          settings: s,
          size: cSize,
          spacing: s.joistSpacing,
          y0: ceiling,
          y1: ceiling + cl.depth,
          role: 'ceiling-joist',
          group: 'ceiling',
          planLevelId: level.id,
          rims: false,
          blocking: false,
          holes: [],
          exterior,
        });
        out.members.push(...r.members);
        if (r.note) out.notes.push(r.note);
      } catch (err) {
        console.error('Framing a ceiling failed', err);
      }
    }
  }
  return out;
}

function areaOf(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}
