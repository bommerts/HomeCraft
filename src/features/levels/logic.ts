// Floor levels, pure plan edits (call inside store.commit): Build New Floor
// on top, Insert New Floor below the current floor, Exchange With Floor
// Above / Below, renumbering, deriving a floor's exterior walls from another
// floor, and Floor Defaults heights. No DOM.
//
// Chief Architect rules [M p.763–766]:
//   - New floors are living floors. Build New Floor adds one above the top
//     floor; Insert New Floor adds one below the Current Floor. Only one
//     floor (Floor 0, the foundation or basement) can be below Floor 1, and
//     it is made by Build Foundation, never by inserting a floor.
//   - "Derive" copies the exterior walls of a floor with their Wall Types
//     and roof directives (not interior walls); "Make new (blank) plan" adds
//     an empty floor.
//   - Floors are numbered from Floor 1 up; the floor heights follow from the
//     floor below (Floor 2's floor = Floor 1's ceiling + floor structure).

import { samePoint, type Vec2 } from '../../core/geometry';
import { copyMaterialOverrides, newId, nonExteriorWallKinds, requestWallMerge, restackLevels, type Level, type PlanData, type PlanStore, type Room, type Wall } from '../../core/model';
import { roomKind, wallKindOf } from '../../core/registry';
import { faceSpans, paintedFace, parseSection, type FaceSpan, type WallSide } from '../rooms/faces';

/** "Floor 3" style names (renumbered automatically); anything else was named by hand. */
const AUTO_NAME = /^Floor \d+$/;

/** Living floors (kind 'floor') in order from the bottom. */
export function livingFloors(d: Pick<PlanData, 'levels'>): Level[] {
  return d.levels.filter((l) => l.kind === 'floor');
}

/** Chief's floor number of a level: Floor 0 below Floor 1 (foundation/basement), then 1, 2... */
export function floorNumber(d: Pick<PlanData, 'levels'>, levelId: string): number {
  const floors = livingFloors(d);
  const i = floors.findIndex((l) => l.id === levelId);
  if (i >= 0) return i + 1;
  return 0;
}

/** Rename "Floor N" levels after their position (hand-made names are kept). */
export function renumberFloors(d: Pick<PlanData, 'levels'>): void {
  livingFloors(d).forEach((l, i) => {
    if (AUTO_NAME.test(l.name)) l.name = `Floor ${i + 1}`;
  });
}

export interface NewFloorOptions {
  /** Copy the exterior walls of this level onto the new floor (Chief: "Derive new plan"). */
  deriveFrom?: string | null;
  name?: string;
  /** Rough ceiling height (default: the plan's new-floor ceiling height). */
  height?: number;
  /** Floor structure under the new floor (default: the plan's). */
  floorThickness?: number;
}

/** A wall a derived floor copies (exteriorParts): a wall, or the part of one that is exterior. */
export interface ExteriorPart extends Wall {
  /**
   * The paint each side shows along the part (its longest face there): paint
   * on the part of a side that looks into one room (a section) becomes the
   * copy's side paint, since the copy looks into none of those rooms.
   */
  faces?: Partial<Record<WallSide, string>>;
}

/** Room kinds that count as outside (Chief: a wall that defines an exterior room is an exterior wall), as for Wall Types. */
const OUTDOOR_KINDS = new Set(['exterior', 'porch']);

/**
 * The walls a floor derived from `levelId` copies: its exterior walls, never
 * interior walls. A wall is exterior where it has an indoor room on one side
 * only: the outside, a deck or a porch is on the other (Chief). A wall a
 * garage or a wing tees into is exterior along part of its length only:
 * only that part is copied (consecutive exterior stretches facing out the
 * same way stay one wall). Parts keep the wall's id, for its painted faces.
 */
export function exteriorParts(store: PlanStore, levelId: string): ExteriorPart[] {
  const indoor = (r: Room | null): boolean => !!r && !OUTDOOR_KINDS.has(roomKind(r));
  const out: ExteriorPart[] = [];
  for (const w of store.wallsOn(levelId)) {
    if (nonExteriorWallKinds.has(w.kind ?? 'wall')) continue;
    const list = (store.wallStretches(levelId).get(w.id) ?? []).filter((st) => indoor(st.left) !== indoor(st.right));
    if (!list.length) continue;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    const runs: { s0: number; s1: number; a: Wall['a']; b: Wall['b']; outside: string }[] = [];
    for (const st of [...list].sort((m, n) => m.s0 - n.s0)) {
      const outside = indoor(st.left) ? 'right' : 'left';
      const last = runs[runs.length - 1];
      if (last && last.outside === outside && Math.abs(st.s0 - last.s1) < 0.01) Object.assign(last, { s1: st.s1, b: st.b });
      else runs.push({ s0: st.s0, s1: st.s1, a: st.a, b: st.b, outside });
    }
    for (const r of runs) {
      const whole = r.s0 < 0.01 && r.s1 > L - 0.01;
      out.push({ ...w, a: { ...(whole ? w.a : r.a) }, b: { ...(whole ? w.b : r.b) }, faces: shownFaces(store, w, r.s0, r.s1) });
    }
  }
  return out;
}

/** The paint each side of wall w shows along s0..s1 (from end a): that of its longest face there. */
function shownFaces(store: PlanStore, w: Wall, s0: number, s1: number): Partial<Record<WallSide, string>> {
  const out: Partial<Record<WallSide, string>> = {};
  for (const side of ['left', 'right'] as const) {
    let best: FaceSpan | null = null;
    let most = 0;
    for (const sp of faceSpans(store, w, side)) {
      const len = Math.min(sp.f1, s1) - Math.max(sp.f0, s0);
      if (len > most) [best, most] = [sp, len];
    }
    const m = best ? paintedFace(store.data, w.id, side, best.room?.id ?? null) : store.data.materials[`${w.id}:${side}`];
    if (m) out[side] = m;
  }
  return out;
}

/**
 * Copy `walls` (exteriorParts of the floor derived from) onto `levelId`.
 * Copies meeting end to end in line merge where they are alike (Auto Merge
 * Collinear Walls) and stand for one wall: the parts of one wall, and the
 * pieces of a wall split where another tees in (older plans: a wall not
 * copied ends there). A break between two walls (Add Break) stays.
 */
function copyWalls(d: PlanData, walls: ExteriorPart[], levelId: string, height: number): number {
  const curveIds = new Map<string, string>();
  const copied = new Set(walls.map((w) => w.id));
  /** Do the copy of `w` and the copy ending beside it at p stand for one wall? */
  const oneWall = (w: Wall, p: Vec2): boolean =>
    walls.some((o) => o !== w && o.id === w.id && (samePoint(o.a, p) || samePoint(o.b, p))) ||
    d.walls.some((o) => o.levelId === w.levelId && !copied.has(o.id) && (samePoint(o.a, p) || samePoint(o.b, p)));
  for (const w of walls) {
    const id = newId('w');
    const { faces, ...wall } = w;
    const copy: Wall = { ...JSON.parse(JSON.stringify(wall)), id, levelId, height };
    // A derived wall is an ordinary wall of the upper type: no pony split,
    // no generated foundation, no raked top; concrete foundation walls
    // become framed walls.
    delete copy.pony;
    delete copy.heightB;
    delete copy.foundationAuto;
    delete copy.footingWidth;
    delete copy.footingDepth;
    if (copy.kind === 'foundation') {
      delete copy.kind;
      delete copy.typeId;
      copy.typeAuto = 'position';
    }
    if (copy.curve) {
      let cid = curveIds.get(copy.curve.id);
      if (!cid) curveIds.set(copy.curve.id, (cid = newId('c')));
      copy.curve = { ...copy.curve, id: cid };
    }
    d.walls.push(copy);
    // Painted faces (siding outside, paint inside) carry over to the new floor, as the sides of the copy.
    copyMaterialOverrides(d, w.id, id);
    if (faces) {
      for (const k of Object.keys(d.materials)) if (parseSection(k)?.wallId === id) delete d.materials[k];
      for (const side of ['left', 'right'] as const) {
        const m = faces[side];
        if (m) d.materials[`${id}:${side}`] = m;
        else delete d.materials[`${id}:${side}`];
      }
    }
    for (const p of [w.a, w.b]) if (oneWall(w, p)) requestWallMerge(d, levelId, p, [id]);
  }
  return walls.length;
}

function makeLevel(d: PlanData, opts: NewFloorOptions): Level {
  return {
    id: newId('L'),
    name: opts.name?.trim() || 'Floor',
    height: opts.height ?? d.settings.ceilingHeight,
    floorThickness: opts.floorThickness ?? d.settings.floorThickness,
    kind: 'floor',
    elevation: 0,
  };
}

/**
 * Build New Floor: a living floor above the top floor. `exterior` are the
 * walls to derive it from (the floor below's exterior walls), if deriving.
 */
export function buildNewFloor(d: PlanData, opts: NewFloorOptions, exterior: Wall[] = []): Level {
  const level = makeLevel(d, opts);
  level.name = opts.name?.trim() || `Floor ${livingFloors(d).length + 1}`;
  d.levels.push(level);
  restackLevels(d.levels);
  if (opts.deriveFrom) copyWalls(d, exterior, level.id, level.height);
  renumberFloors(d);
  return level;
}

/** Why Insert New Floor can't insert below `levelId` (null when it can). */
export function insertBlocked(d: Pick<PlanData, 'levels'>, levelId: string): string | null {
  const level = d.levels.find((l) => l.id === levelId);
  if (!level) return 'There is no current floor.';
  if (level.kind !== 'floor') {
    return 'Only one floor can be below Floor 1: the foundation or basement (Floor 0). Insert New Floor adds a living floor below the current floor; go up to Floor 1 to insert a floor below it, or use Build Foundation to make a basement.';
  }
  return null;
}

/**
 * Insert New Floor: a living floor directly below the current floor (which
 * moves up with everything above it). Never below Floor 0: a foundation or
 * basement stays the lowest level and follows the new Floor 1.
 */
export function insertNewFloor(d: PlanData, belowLevelId: string, opts: NewFloorOptions, exterior: Wall[] = []): Level | null {
  if (insertBlocked(d, belowLevelId)) return null;
  const i = d.levels.findIndex((l) => l.id === belowLevelId);
  const level = makeLevel(d, opts);
  d.levels.splice(i, 0, level);
  restackLevels(d.levels);
  if (opts.deriveFrom) copyWalls(d, exterior, level.id, level.height);
  // The floors are numbered by position: the new one takes the current floor's number.
  if (!opts.name?.trim()) level.name = `Floor ${livingFloors(d).indexOf(level) + 1}`;
  renumberFloors(d);
  return level;
}

/** The living floor next to `levelId` that Exchange With Floor Above/Below swaps with, if any. */
export function exchangePartner(d: Pick<PlanData, 'levels'>, levelId: string, dir: 1 | -1): Level | undefined {
  const i = d.levels.findIndex((l) => l.id === levelId);
  const me = d.levels[i];
  const other = d.levels[i + dir];
  return me?.kind === 'floor' && other?.kind === 'floor' ? other : undefined;
}

/** Exchange With Floor Above (dir 1) / Below (-1): the two floors swap places (and numbers). */
export function exchangeFloors(d: PlanData, levelId: string, dir: 1 | -1): boolean {
  const other = exchangePartner(d, levelId, dir);
  if (!other) return false;
  const i = d.levels.findIndex((l) => l.id === levelId);
  const j = i + dir;
  [d.levels[i], d.levels[j]] = [d.levels[j], d.levels[i]];
  // Auto names follow the position; swap hand-made names' numbers too.
  renumberFloors(d);
  restackLevels(d.levels);
  return true;
}

/**
 * Set a level's rough ceiling (Floor Defaults), inside a commit. Walls at
 * the old default height follow (rooms that use the default); half walls,
 * knee walls and other custom heights stay. The floors above move with it.
 */
export function setCeilingHeight(d: PlanData, levelId: string, height: number): void {
  const l = d.levels.find((x) => x.id === levelId);
  if (!l || !(height > 0)) return;
  const old = l.height;
  if (Math.abs(height - old) < 1e-6) return;
  l.height = Math.round(height * 1000) / 1000;
  for (const w of d.walls) {
    if (w.levelId !== l.id || Math.abs(w.height - old) > 1e-6) continue;
    const k = wallKindOf(w);
    if (k.boundsRooms === false || (k.hostsOpenings === false && k.exterior === false)) continue;
    if (typeof w.heightB === 'number' && Math.abs(w.heightB - old) > 1e-6) continue;
    w.height = l.height;
    if (typeof w.heightB === 'number') w.heightB = l.height;
  }
  restackLevels(d.levels);
}

/**
 * Set a floor's absolute floor height (Floor Defaults, floors above Floor 1):
 * the floor below's ceiling changes so this floor lands there.
 */
export function setFloorElevation(d: PlanData, levelId: string, elevation: number): boolean {
  const i = d.levels.findIndex((l) => l.id === levelId);
  const l = d.levels[i];
  const below = d.levels[i - 1];
  if (!l || !below || l.kind !== 'floor' || below.kind !== 'floor') return false;
  const ceiling = elevation - l.floorThickness - below.elevation;
  if (ceiling < 24) return false;
  setCeilingHeight(d, below.id, ceiling);
  return true;
}

/** Remove a level and everything on it (Delete Current Floor), then renumber. Returns the floor to show next. */
export function deleteFloor(d: PlanData, levelId: string): string | null {
  const i = d.levels.findIndex((l) => l.id === levelId);
  if (i < 0) return null;
  // Chief: the floor above becomes the Current Floor, else the one below.
  const next = d.levels[i + 1] ?? d.levels[i - 1];
  d.levels.splice(i, 1);
  restackLevels(d.levels);
  renumberFloors(d);
  return next?.id ?? null;
}
