// Pure geometry for things set into roof planes: skylight rectangles and
// dormers (their walls, little roof planes and the opening they cut in the
// main roof). Used by the normalizer, the plan drawer and the 3D builders.

import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { ccw, insideOrOn } from './poly';
import { verticalThickness, type Dormer, type RoofSettings, type Skylight } from './types';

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

/** The roof plane (not a dormer's) on a level under plan point p: the preferred id if it covers p, else the highest. */
export function hostPlaneAt(planes: RoofPlane[], levelId: string, p: Vec2, preferId?: string): RoofPlane | null {
  const cands = planes.filter((x) => x.levelId === levelId && !x.dormerId && x.outline.length >= 3 && insideOrOn(p, x.outline, 0.01));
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
}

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
  const wallH = Math.max(12, dm.wallHeight);
  const plate = H0 + wallH;
  const w2 = Math.max(12, dm.width) / 2;
  const o = Math.max(0, dm.overhang);
  const toPlan = (x: number, y: number): Vec2 => add(add(O, scale(a, x)), scale(u, y));
  const yMain = (h: number): number => (h - H0) / k;
  const frame: DormerFrame = { O, a, u, H0, k, plate, toPlan };
  const common = { thickness: 0, rafterDepth: rs.rafterDepth, framing: rs.roofFraming, auto: false, material: host.material };
  const planes: Omit<RoofPlane, 'id' | 'levelId'>[] = [];
  const poly = (pts: [number, number][]): Vec2[] => ccw(pts.map(([x, y]) => toPlan(x, y)));
  let type = dm.type;
  let pd = dm.pitch;
  if (type === 'shed') {
    // The shed roof must meet the main roof before the top of the plane (the ridge).
    const room = Math.max(...host.outline.map((q) => runOf(host, q))) - runOf(host, O);
    const rise = wallH + verticalThickness(rs.roofThickness, pd);
    const fit = 12 * (k - rise / Math.max(1, room * 0.9));
    pd = Math.max(0.5, Math.min(pd, P - 1, fit));
  } else pd = Math.max(2, pd);
  const Td = verticalThickness(rs.roofThickness, pd);
  const baseD = plate + Td;
  const kd = pd / 12;
  const yv = (x: number): number => yMain(baseD + kd * (x + w2));
  if (type === 'hip' && yv(0) <= w2 + 1) type = 'gable';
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
    const side = (sign: 1 | -1): void => {
      const pts: [number, number][] =
        type === 'hip'
          ? [
              [-w2 - o, -o],
              [0, w2],
              [0, ridgeEnd],
              [-w2 - o, eaveEnd],
            ]
          : [
              [-w2 - o, -o],
              [0, -o],
              [0, ridgeEnd],
              [-w2 - o, eaveEnd],
            ];
      planes.push({
        ...common,
        outline: poly(pts.map(([x, y]) => [x * sign, y])),
        baseA: toPlan(-w2 * sign, 0),
        baseB: toPlan(-w2 * sign, 12),
        up: scale(a, sign),
        baseHeight: baseD,
        pitch: pd,
        thickness: Td,
      });
    };
    side(1);
    side(-1);
    if (type === 'hip') {
      planes.push({
        ...common,
        outline: poly([
          [-w2 - o, -o],
          [w2 + o, -o],
          [0, w2],
        ]),
        baseA: toPlan(-w2, 0),
        baseB: toPlan(w2, 0),
        up: { ...u },
        baseHeight: baseD,
        pitch: pd,
        thickness: Td,
      });
    }
    hole = poly([
      [-w2, 0],
      [w2, 0],
      [w2, yv(-w2)],
      [0, ridgeEnd],
      [-w2, yv(-w2)],
    ]);
    front =
      type === 'hip'
        ? [
            { x: -w2, y: H0 - 1.5 },
            { x: w2, y: H0 - 1.5 },
            { x: w2, y: plate },
            { x: -w2, y: plate },
          ]
        : [
            { x: -w2, y: H0 - 1.5 },
            { x: w2, y: H0 - 1.5 },
            { x: w2, y: plate },
            { x: 0, y: plate + kd * w2 },
            { x: -w2, y: plate },
          ];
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
  return { frame, planes, hole, front, window, cheek };
}

/** Distance of a plan point from a plane's baseline, uphill. */
export function runOf(plane: RoofPlane, p: Vec2): number {
  return dot(sub(p, plane.baseA), plane.up);
}
