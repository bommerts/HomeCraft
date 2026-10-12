// Pure geometry for things set into roof planes: skylight rectangles and
// dormers (their walls, little roof planes and the opening they cut in the
// main roof). Used by the normalizer, the plan drawer and the 3D builders.

import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { ccw, insideOrOn, lineInside } from './poly';
import { twoPitchDormer, verticalThickness, type Dormer, type DormerType, type RoofSettings, type Skylight } from './types';

/** Unit vector along a plane's eave (perpendicular to `up`). */
export const alongOf = (p: RoofPlane): Vec2 => ({ x: p.up.y, y: -p.up.x });
export const secantOf = (p: RoofPlane): number => Math.sqrt(1 + (p.pitch / 12) ** 2);

/** The plan rectangle of a skylight (width along the eave, length measured on the slope). */
export function skylightRect(sk: Pick<Skylight, 'center' | 'width' | 'length'>, plane: RoofPlane): Vec2[] {
  const a = alongOf(plane);
  const u = plane.up;
  const hw = sk.width / 2;
  const hr = sk.length / secantOf(plane) / 2;
  const c = sk.center;
  return ccw([add(add(c, scale(a, -hw)), scale(u, -hr)), add(add(c, scale(a, hw)), scale(u, -hr)), add(add(c, scale(a, hw)), scale(u, hr)), add(add(c, scale(a, -hw)), scale(u, hr))]);
}

/** Points of a skylight's shape in its own frame (x along the eave, y up the slope on the surface). */
export function skylightShape(sk: Pick<Skylight, 'width' | 'length' | 'shape'>, segments = 24): Vec2[] {
  const hw = sk.width / 2;
  const hl = sk.length / 2;
  if (!sk.shape || sk.shape === 'rect') return [{ x: -hw, y: -hl }, { x: hw, y: -hl }, { x: hw, y: hl }, { x: -hw, y: hl }];
  const ry = sk.shape === 'circle' ? hw : hl;
  const out: Vec2[] = [];
  for (let i = 0; i < segments; i++) {
    const t = (2 * Math.PI * i) / segments;
    out.push({ x: hw * Math.cos(t), y: ry * Math.sin(t) });
  }
  return out;
}

/** The plan outline of a skylight or roof hole on its plane (rectangle, circle or oval). */
export function skylightOutline(sk: Pick<Skylight, 'center' | 'width' | 'length' | 'shape'>, plane: RoofPlane): Vec2[] {
  if (!sk.shape || sk.shape === 'rect') return skylightRect(sk, plane);
  const a = alongOf(plane);
  const sec = secantOf(plane);
  return ccw(skylightShape(sk).map((q) => add(add(sk.center, scale(a, q.x)), scale(plane.up, q.y / sec))));
}

/** The roof plane (not a dormer's) on a level under plan point p: the preferred id if it covers p, else the highest. */
export function hostPlaneAt(planes: RoofPlane[], levelId: string, p: Vec2, preferId?: string): RoofPlane | null {
  const cands = planes.filter((x) => x.levelId === levelId && !x.dormerId && !x.returnOf && x.outline.length >= 3 && insideOrOn(p, x.outline, 0.01));
  if (!cands.length) return null;
  const pref = cands.find((x) => x.id === preferId);
  if (pref) return pref;
  return cands.sort((a, b) => roofHeightAt(b, p) - roofHeightAt(a, p))[0];
}

export interface DormerFrame {
  /** Front wall outer face centre (plan), across-direction, uphill direction. */
  O: Vec2;
  a: Vec2;
  u: Vec2;
  /** Main roof height at O, and its rise per inch of run. */
  H0: number;
  k: number;
  /** Top of the dormer's walls. */
  plate: number;
  toPlan: (x: number, y: number) => Vec2;
}

export interface DormerGeom {
  frame: DormerFrame;
  /** The little roof planes (ids and levels filled in by the caller). */
  planes: Omit<RoofPlane, 'id' | 'levelId'>[];
  /** Opening cut in the host plane (plan polygon). */
  hole: Vec2[];
  /** Front wall outline in (x across, absolute height), and the window opening in it. */
  front: Vec2[];
  window: Vec2[] | null;
  /** Cheek wall outline in (y uphill run, absolute height). */
  cheek: Vec2[];
  /** The wall height and pitch actually used (lowered to keep the dormer's ridge under the main ridge). */
  wallHeight: number;
  pitch: number;
  /** The Second Pitch used (Gambrel, Mansard), and the type built (a Hip or Mansard too small for its hips falls back to Gable or Gambrel). */
  upperPitch: number;
  type: DormerType;
}

/** Second Pitch and In from Eave for new two-pitch dormers (a flatter upper roof, starting about 1' in from the eave). */
export const SECOND_PITCH: Record<'gambrel' | 'mansard', { pitch: number; inFromEave: number }> = { gambrel: { pitch: 5, inFromEave: 18 }, mansard: { pitch: 4, inFromEave: 14 } };

/** Inches the top of a dormer stays below the ridge of the roof it stands on. */
export const DORMER_RIDGE_CLEARANCE = 4;

export const WALL_T = 3.5;

/** Dormer walls, roof planes and the opening, in plan, for a dormer on a host plane. */
export function dormerGeometry(dm: Dormer, host: RoofPlane, rs: RoofSettings): DormerGeom | null {
  const P = host.pitch;
  if (P < 2) return null;
  const k = P / 12;
  const u = host.up;
  const a = perp(u);
  const O = dm.at;
  const H0 = roofHeightAt(host, O);
  let wallH = Math.max(12, dm.wallHeight);
  const w2 = Math.max(12, dm.width) / 2;
  const o = Math.max(0, dm.overhang);
  const toPlan = (x: number, y: number): Vec2 => add(add(O, scale(a, x)), scale(u, y));
  const yMain = (h: number): number => (h - H0) / k;
  const common = { thickness: 0, rafterDepth: rs.rafterDepth, framing: rs.roofFraming, auto: false, material: host.material };
  const planes: Omit<RoofPlane, 'id' | 'levelId'>[] = [];
  const poly = (pts: [number, number][]): Vec2[] => ccw(pts.map(([x, y]) => toPlan(x, y)));
  let type = dm.type;
  let pd = dm.pitch;
  const two = twoPitchDormer(type);
  let p2 = two ? Math.max(0.5, dm.upperPitch ?? SECOND_PITCH[type as 'gambrel' | 'mansard'].pitch) : pd;
  // Gambrel/Mansard: where the upper pitch starts, measured in from the cheek wall's outer face
  // (In from Eave less the overhang; the break stays between the wall and the middle).
  const inFrom = two ? Math.max(1, Math.min(w2 - 2, (dm.inFromEave ?? SECOND_PITCH[type as 'gambrel' | 'mansard'].inFromEave) - o)) : w2;
  /** Rise of the roof's top from the cheek wall line to the ridge. */
  const riseOf = (pa: number, pb: number): number => (pa / 12) * inFrom + (pb / 12) * (w2 - inFrom);
  if (type === 'shed') {
    // The shed roof must meet the main roof before the top of the plane (the ridge).
    const room = Math.max(...host.outline.map((q) => runOf(host, q))) - runOf(host, O);
    const rise = wallH + verticalThickness(rs.roofThickness, pd);
    const fit = 12 * (k - rise / Math.max(1, room * 0.9));
    pd = Math.max(0.5, Math.min(pd, P - 1, fit));
  } else {
    pd = Math.max(2, pd);
    if (!two) p2 = pd;
    // Chief's auto dormers tie into the main roof below its ridge: lower the
    // walls (to 24" at least), then the pitch, so the dormer's ridge stays under it.
    const span = lineInside(host.outline, O, u).find(([t0, t1]) => t0 <= 0.5 && t1 >= -0.5);
    if (span) {
      const limit = H0 + k * span[1] - DORMER_RIDGE_CLEARANCE;
      const Tv = verticalThickness(rs.roofThickness, pd);
      const over = H0 + wallH + Tv + riseOf(pd, p2) - limit;
      if (over > 0) wallH = Math.max(Math.min(24, wallH), wallH - over);
      const left = limit - (H0 + wallH + Tv);
      const rise = riseOf(pd, p2);
      if (left < rise && rise > 0) {
        const f = Math.max(0, left) / rise;
        pd = Math.max(2, Math.min(pd, pd * f - 0.25));
        p2 = two ? Math.max(0.5, Math.min(p2, p2 * f - 0.25)) : pd;
      }
    }
  }
  const plate = H0 + wallH;
  const frame: DormerFrame = { O, a, u, H0, k, plate, toPlan };
  const Td = verticalThickness(rs.roofThickness, pd);
  const T2 = verticalThickness(rs.roofThickness, p2);
  const baseD = plate + Td;
  const kd = pd / 12;
  const k2 = p2 / 12;
  // The break between the pitches on the left side (x < 0); 0 (the ridge) for one pitch.
  const xb = -w2 + inFrom;
  const hb = baseD + kd * inFrom;
  /** Height of the dormer roof's top at x across (symmetric about the ridge). */
  const hAt = (x: number): number => {
    const ax = -Math.abs(x);
    return ax <= xb ? baseD + kd * (ax + w2) : hb + k2 * (ax - xb);
  };
  const yv = (x: number): number => yMain(hAt(x));
  if (type === 'hip' && yv(0) <= w2 + 1) type = 'gable';
  if (type === 'mansard' && yv(0) <= w2 + 1) type = 'gambrel';
  let hole: Vec2[];
  let front: Vec2[];
  let cheek: Vec2[];
  if (type === 'shed') {
    if (k - kd < 0.02) return null;
    const ym = (baseD - H0) / (k - kd);
    const yc = wallH / (k - kd);
    planes.push({
      ...common,
      outline: poly([
        [-w2 - o, -o],
        [w2 + o, -o],
        [w2 + o, ym],
        [-w2 - o, ym],
      ]),
      baseA: toPlan(-w2, 0),
      baseB: toPlan(w2, 0),
      up: { ...u },
      baseHeight: baseD,
      pitch: pd,
      thickness: Td,
    });
    hole = poly([
      [-w2, 0],
      [w2, 0],
      [w2, ym],
      [-w2, ym],
    ]);
    front = [
      { x: -w2, y: H0 - 1.5 },
      { x: w2, y: H0 - 1.5 },
      { x: w2, y: plate },
      { x: -w2, y: plate },
    ];
    cheek = [
      { x: 0, y: H0 - 1.5 },
      { x: yc, y: plate + kd * yc - 1.5 },
      { x: yc, y: plate + kd * yc },
      { x: 0, y: plate },
    ];
  } else {
    const ridgeEnd = yv(0);
    const eaveEnd = yv(-w2 - o);
    const brk = yv(xb);
    const hipped = type === 'hip' || type === 'mansard';
    /** A plane on both sides: `pts` on the left (x < 0), mirrored for the right. */
    const sides = (pts: [number, number][], baseX: number, baseY: number, baseHeight: number, pitch: number, thickness: number): void => {
      for (const sign of [1, -1] as const) {
        planes.push({
          ...common,
          outline: poly(pts.map(([x, y]) => [x * sign, y])),
          baseA: toPlan(baseX * sign, baseY),
          baseB: toPlan(baseX * sign, baseY + 12),
          up: scale(a, sign),
          baseHeight,
          pitch,
          thickness,
        });
      }
    };
    /** A plane facing the front, rising up the main roof. */
    const facing = (pts: [number, number][], baseY: number, baseHeight: number, pitch: number, thickness: number): void => {
      planes.push({ ...common, outline: poly(pts), baseA: toPlan(-w2, baseY), baseB: toPlan(w2, baseY), up: { ...u }, baseHeight, pitch, thickness });
    };
    if (type === 'gable') {
      sides([[-w2 - o, -o], [0, -o], [0, ridgeEnd], [-w2 - o, eaveEnd]], -w2, 0, baseD, pd, Td);
    } else if (type === 'hip') {
      sides([[-w2 - o, -o], [0, w2], [0, ridgeEnd], [-w2 - o, eaveEnd]], -w2, 0, baseD, pd, Td);
      facing([[-w2 - o, -o], [w2 + o, -o], [0, w2]], 0, baseD, pd, Td);
    } else if (type === 'gambrel') {
      sides([[-w2 - o, -o], [xb, -o], [xb, brk], [-w2 - o, eaveEnd]], -w2, 0, baseD, pd, Td);
      sides([[xb, -o], [0, -o], [0, ridgeEnd], [xb, brk]], xb, 0, hb, p2, T2);
    } else {
      // Mansard: a lower ring of steep planes and a hipped upper roof, hips at 45 degrees.
      const yb = inFrom;
      sides([[-w2 - o, -o], [xb, yb], [xb, brk], [-w2 - o, eaveEnd]], -w2, 0, baseD, pd, Td);
      sides([[xb, yb], [0, w2], [0, ridgeEnd], [xb, brk]], xb, 0, hb, p2, T2);
      facing([[-w2 - o, -o], [w2 + o, -o], [-xb, yb], [xb, yb]], 0, baseD, pd, Td);
      facing([[xb, yb], [-xb, yb], [0, w2]], yb, hb, p2, T2);
    }
    hole = two
      ? poly([
          [-w2, 0],
          [w2, 0],
          [w2, yv(-w2)],
          [-xb, brk],
          [0, ridgeEnd],
          [xb, brk],
          [-w2, yv(-w2)],
        ])
      : poly([
          [-w2, 0],
          [w2, 0],
          [w2, yv(-w2)],
          [0, ridgeEnd],
          [-w2, yv(-w2)],
        ]);
    const base: Vec2[] = [
      { x: -w2, y: H0 - 1.5 },
      { x: w2, y: H0 - 1.5 },
      { x: w2, y: plate },
    ];
    if (hipped) front = [...base, { x: -w2, y: plate }];
    else if (type === 'gambrel') {
      // The front wall follows the underside of both pitches up to the ridge.
      front = [
        ...base,
        { x: -xb, y: hb - Td },
        { x: -xb, y: hb - T2 },
        { x: 0, y: hAt(0) - T2 },
        { x: xb, y: hb - T2 },
        { x: xb, y: hb - Td },
        { x: -w2, y: plate },
      ];
    } else front = [...base, { x: 0, y: plate + kd * w2 }, { x: -w2, y: plate }];
    const yEnd = wallH / k;
    cheek = [
      { x: 0, y: H0 - 1.5 },
      { x: yEnd, y: plate - 1.5 },
      { x: yEnd, y: plate },
      { x: 0, y: plate },
    ];
  }
  let window: Vec2[] | null = null;
  const ww = Math.min(dm.windowWidth, 2 * w2 - 2 * WALL_T - 4);
  const wh = Math.min(dm.windowHeight, wallH - 8);
  if (ww >= 8 && wh >= 8) {
    const sill = H0 + Math.max(4, (wallH - wh) / 2);
    window = [
      { x: -ww / 2, y: sill },
      { x: ww / 2, y: sill },
      { x: ww / 2, y: sill + wh },
      { x: -ww / 2, y: sill + wh },
    ];
  }
  return { frame, planes, hole, front, window, cheek, wallHeight: wallH, pitch: pd, upperPitch: p2, type };
}

/** Distance of a plan point from a plane's baseline, uphill. */
export function runOf(plane: RoofPlane, p: Vec2): number {
  return dot(sub(p, plane.baseA), plane.up);
}
