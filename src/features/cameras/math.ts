// Pure math for cameras, sections, walkthrough paths and panoramas (no DOM,
// no WebGL), so it can be unit-tested in node.
//
// Conventions: plan x right, plan y down; world X = plan x, world Z = plan y,
// world Y up. Clip planes use three.js's convention: a point p is KEPT when
// dot(normal, p) + constant >= 0 and clipped (removed) otherwise.

import type { Vec2 } from '../../core/geometry';

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export interface PlaneLike {
  normal: Vec3;
  constant: number;
}

const TAU = Math.PI * 2;

// ---------------------------------------------------------------------------
// Equirectangular panoramas
//
// u runs 0..1 left to right (longitude), v runs 0..1 top to bottom
// (latitude). The image centre (0.5, 0.5) looks along the heading `yaw`
// (yaw 0 = world -Z, increasing yaw turns right, toward +X); moving right in
// the image turns right; the top row looks straight up.

/** World direction (unit) for an equirectangular image coordinate. */
export function equirectToDirection(u: number, v: number, yaw = 0): Vec3 {
  const lon = (u - 0.5) * TAU + yaw;
  const lat = (0.5 - v) * Math.PI;
  const c = Math.cos(lat);
  return { x: c * Math.sin(lon), y: Math.sin(lat), z: -c * Math.cos(lon) };
}

/** Equirectangular image coordinate (u in [0, 1), v in [0, 1]) of a world direction. */
export function directionToEquirect(d: Vec3, yaw = 0): { u: number; v: number } {
  const L = Math.hypot(d.x, d.y, d.z) || 1;
  const y = Math.max(-1, Math.min(1, d.y / L));
  const lat = Math.asin(y);
  const lon = Math.atan2(d.x, -d.z) - yaw;
  let u = lon / TAU + 0.5;
  u -= Math.floor(u);
  if (u >= 1) u = 0;
  return { u, v: 0.5 - lat / Math.PI };
}

/** The panorama heading (see equirectToDirection) of a horizontal look direction. */
export function yawOfDirection(d: Vec3): number {
  return Math.atan2(d.x, -d.z);
}

/** Panorama sizes are 2:1; widths are multiples of 4 so the cube faces are whole pixels. */
export function panoramaSize(width: number): { width: number; height: number; face: number } {
  const w = Math.max(256, Math.round(width / 4) * 4);
  return { width: w, height: w / 2, face: w / 4 };
}

// ---------------------------------------------------------------------------
// Catmull-Rom splines (centripetal, so paths never loop or overshoot at
// sharp corners) and arc-length sampling for walkthrough paths.

function catmullRomPoint(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: number, alpha: number): Vec2 {
  const knot = (a: Vec2, b: Vec2, prev: number): number => prev + Math.max(Math.pow(Math.hypot(b.x - a.x, b.y - a.y), alpha), 1e-6);
  const t0 = 0;
  const t1 = knot(p0, p1, t0);
  const t2 = knot(p1, p2, t1);
  const t3 = knot(p2, p3, t2);
  const tt = t1 + (t2 - t1) * t;
  const lerp = (a: Vec2, b: Vec2, ta: number, tb: number): Vec2 => {
    const k = tb - ta === 0 ? 0 : (tt - ta) / (tb - ta);
    return { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k };
  };
  const a1 = lerp(p0, p1, t0, t1);
  const a2 = lerp(p1, p2, t1, t2);
  const a3 = lerp(p2, p3, t2, t3);
  const b1 = lerp(a1, a2, t0, t2);
  const b2 = lerp(a2, a3, t1, t3);
  return lerp(b1, b2, t1, t2);
}

/** Drop consecutive duplicate points (and a closing point equal to the first). */
export function cleanPath(points: Vec2[], closed = false, eps = 0.5): Vec2[] {
  const out: Vec2[] = [];
  for (const p of points) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(p.x - last.x, p.y - last.y) > eps) out.push({ x: p.x, y: p.y });
  }
  if (closed && out.length > 2) {
    const a = out[0];
    const b = out[out.length - 1];
    if (Math.hypot(a.x - b.x, a.y - b.y) <= eps) out.pop();
  }
  return out;
}

/**
 * A smooth curve through the control points, as a polyline with a point
 * every `step` inches or so. Passes through every control point.
 */
export function catmullRom(points: Vec2[], opts: { closed?: boolean; step?: number; alpha?: number } = {}): Vec2[] {
  const closed = !!opts.closed;
  const pts = cleanPath(points, closed);
  if (pts.length < 2) return pts.map((p) => ({ ...p }));
  const step = Math.max(opts.step ?? 4, 0.25);
  const alpha = opts.alpha ?? 0.5;
  const n = pts.length;
  const at = (i: number): Vec2 => {
    if (closed) return pts[((i % n) + n) % n];
    if (i < 0) return { x: 2 * pts[0].x - pts[1].x, y: 2 * pts[0].y - pts[1].y };
    if (i >= n) return { x: 2 * pts[n - 1].x - pts[n - 2].x, y: 2 * pts[n - 1].y - pts[n - 2].y };
    return pts[i];
  };
  const segments = closed ? n : n - 1;
  const out: Vec2[] = [{ ...pts[0] }];
  for (let i = 0; i < segments; i++) {
    const p0 = at(i - 1);
    const p1 = at(i);
    const p2 = at(i + 1);
    const p3 = at(i + 2);
    const L = Math.hypot(p2.x - p1.x, p2.y - p1.y);
    const count = Math.max(1, Math.ceil(L / step));
    for (let k = 1; k <= count; k++) {
      out.push(k === count ? { ...p2 } : catmullRomPoint(p0, p1, p2, p3, k / count, alpha));
    }
  }
  return out;
}

/** A polyline with cumulative distances, for sampling by distance travelled. */
export interface SampledPath {
  pts: Vec2[];
  /** cum[i] = distance from pts[0] to pts[i] along the polyline. */
  cum: number[];
  length: number;
  closed: boolean;
}

export function samplePath(points: Vec2[], opts: { closed?: boolean; step?: number } = {}): SampledPath {
  const closed = !!opts.closed && cleanPath(points, true).length > 2;
  const pts = catmullRom(points, { closed, step: opts.step ?? 3 });
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y));
  return { pts, cum, length: cum[cum.length - 1] ?? 0, closed };
}

/** Position and unit tangent at distance s along a sampled path (clamped, or wrapped when closed). */
export function pointAtDistance(path: SampledPath, s: number): { p: Vec2; tangent: Vec2; index: number } {
  const { pts, cum, length } = path;
  if (pts.length === 0) return { p: { x: 0, y: 0 }, tangent: { x: 1, y: 0 }, index: 0 };
  if (pts.length === 1 || length <= 0) return { p: { ...pts[0] }, tangent: { x: 1, y: 0 }, index: 0 };
  let d = s;
  if (path.closed) d = ((d % length) + length) % length;
  else d = Math.max(0, Math.min(length, d));
  // Binary search for the segment containing d.
  let lo = 0;
  let hi = cum.length - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (cum[mid] <= d) lo = mid;
    else hi = mid;
  }
  const a = pts[lo];
  const b = pts[hi];
  const segLen = cum[hi] - cum[lo];
  const t = segLen > 0 ? (d - cum[lo]) / segLen : 0;
  const L = Math.hypot(b.x - a.x, b.y - a.y) || 1;
  return { p: { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }, tangent: { x: (b.x - a.x) / L, y: (b.y - a.y) / L }, index: lo };
}

// ---------------------------------------------------------------------------
// Cross sections and elevations

/** Unit vector along a line and its perpendicular (screen-right of the drawing direction, since y runs down). */
export function lineFrame(a: Vec2, b: Vec2): { u: Vec2; n: Vec2; length: number } {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const L = Math.hypot(dx, dy);
  const u = L > 1e-9 ? { x: dx / L, y: dy / L } : { x: 1, y: 0 };
  return { u, n: { x: -u.y, y: u.x }, length: L };
}

/**
 * Which side of the cut line a section should look toward: the side holding
 * `center` (the middle of the building), so a line drawn beside the house
 * gives an elevation of it and a cut through it looks into the larger part.
 * Returns +1 to look along the line's right normal (see lineFrame), else -1.
 */
export function chooseLookSide(a: Vec2, b: Vec2, center: Vec2): 1 | -1 {
  const { n } = lineFrame(a, b);
  const side = (center.x - a.x) * n.x + (center.y - a.y) * n.y;
  return side < -1e-6 ? -1 : 1;
}

/** Plan direction a section with this line and look side views toward. */
export function sectionDirection(a: Vec2, b: Vec2, look: 1 | -1): Vec2 {
  const { n } = lineFrame(a, b);
  return { x: n.x * look, y: n.y * look };
}

/** A vertical clip plane through plan point p that keeps everything on the `keep` side. */
export function verticalPlane(p: Vec2, keep: Vec2): PlaneLike {
  const L = Math.hypot(keep.x, keep.y) || 1;
  const normal = { x: keep.x / L, y: 0, z: keep.y / L };
  return { normal, constant: -(normal.x * p.x + normal.z * p.y) };
}

/** The section's cut plane: removes everything on the viewer's side of the line. */
export function sectionPlane(a: Vec2, b: Vec2, look: 1 | -1): PlaneLike {
  return verticalPlane(a, sectionDirection(a, b, look));
}

export interface SectionSpec {
  a: Vec2;
  b: Vec2;
  look: 1 | -1;
  /** Keep only what lies within this distance beyond the cut line (0 / absent = no back clip). */
  backClip?: number;
  /** Clip the sides at the ends of the cut line. */
  clipSides?: boolean;
  /** Keep only heights between these absolute values. */
  clipY?: [number, number] | null;
}

/** All clip planes of a section: front cut, optional back clip, sides and top/bottom. */
export function sectionPlanes(s: SectionSpec): PlaneLike[] {
  const dir = sectionDirection(s.a, s.b, s.look);
  const out: PlaneLike[] = [verticalPlane(s.a, dir)];
  if (s.backClip && s.backClip > 0) {
    const far = { x: s.a.x + dir.x * s.backClip, y: s.a.y + dir.y * s.backClip };
    out.push(verticalPlane(far, { x: -dir.x, y: -dir.y }));
  }
  if (s.clipSides) {
    const { u } = lineFrame(s.a, s.b);
    out.push(verticalPlane(s.a, u));
    out.push(verticalPlane(s.b, { x: -u.x, y: -u.y }));
  }
  if (s.clipY) {
    const [y0, y1] = s.clipY;
    out.push({ normal: { x: 0, y: 1, z: 0 }, constant: -y0 });
    out.push({ normal: { x: 0, y: -1, z: 0 }, constant: y1 });
  }
  return out;
}

/** Signed distance of a point from a plane (>= 0 means kept). */
export function planeDistance(plane: PlaneLike, p: Vec3): number {
  return plane.normal.x * p.x + plane.normal.y * p.y + plane.normal.z * p.z + plane.constant;
}

/** Is a point kept by every plane? */
export function keptByPlanes(planes: PlaneLike[], p: Vec3, eps = 1e-6): boolean {
  return planes.every((pl) => planeDistance(pl, p) >= -eps);
}

/**
 * Intervals (as distances t along a->b from a, unclamped to the segment)
 * where the infinite line through a and b lies inside a polygon.
 */
export function lineIntervals(a: Vec2, b: Vec2, poly: Vec2[]): [number, number][] {
  const { u, n } = lineFrame(a, b);
  const ts: number[] = [];
  const m = poly.length;
  for (let i = 0; i < m; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % m];
    const dp = (p.x - a.x) * n.x + (p.y - a.y) * n.y;
    const dq = (q.x - a.x) * n.x + (q.y - a.y) * n.y;
    if ((dp > 0) === (dq > 0)) continue;
    const k = dp / (dp - dq);
    const x = p.x + (q.x - p.x) * k;
    const y = p.y + (q.y - p.y) * k;
    ts.push((x - a.x) * u.x + (y - a.y) * u.y);
  }
  ts.sort((x, y) => x - y);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < ts.length; i += 2) if (ts[i + 1] - ts[i] > 1e-6) out.push([ts[i], ts[i + 1]]);
  return out;
}

/** Merge overlapping intervals. */
export function mergeIntervals(list: [number, number][]): [number, number][] {
  const s = [...list].sort((x, y) => x[0] - y[0]);
  const out: [number, number][] = [];
  for (const [a, b] of s) {
    const last = out[out.length - 1];
    if (last && a <= last[1] + 1e-6) last[1] = Math.max(last[1], b);
    else out.push([a, b]);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Perspective camera helpers

/** Plan heading (radians, atan2 in plan x/y: 0 = +x, clockwise on screen) and pitch of a camera. */
export function headingPitch(position: Vec3, target: Vec3): { heading: number; pitch: number; distance: number } {
  const dx = target.x - position.x;
  const dz = target.z - position.z;
  const h = Math.hypot(dx, dz);
  return { heading: Math.atan2(dz, dx), pitch: Math.atan2(target.y - position.y, h), distance: h };
}

/** The point a camera at `position` looks at, `distance` away horizontally. */
export function targetFrom(position: Vec3, heading: number, pitch: number, distance: number): Vec3 {
  const d = Math.max(distance, 1);
  return {
    x: position.x + Math.cos(heading) * d,
    y: position.y + Math.tan(Math.max(-1.45, Math.min(1.45, pitch))) * d,
    z: position.z + Math.sin(heading) * d,
  };
}

/** Distance from p to the segment a-b. */
export function segmentDistance(p: Vec2, a: Vec2, b: Vec2): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const L2 = dx * dx + dy * dy;
  const t = L2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / L2)) : 0;
  return Math.hypot(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
}

/** Do the segments p0-p1 and a-b cross (touching counts)? */
export function segmentsCross(p0: Vec2, p1: Vec2, a: Vec2, b: Vec2): boolean {
  const o = (p: Vec2, q: Vec2, r: Vec2): number => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
  const d1 = o(a, b, p0);
  const d2 = o(a, b, p1);
  const d3 = o(p0, p1, a);
  const d4 = o(p0, p1, b);
  return ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0));
}

/**
 * Camera Bumps Off Walls: does a camera moving from p0 to p1 (plan points)
 * pass through the wall a-b, or come closer than `radius` to its face?
 * Moving away from a wall it is already too close to is allowed.
 */
/**
 * Hide Camera-Facing Exterior Walls [M p.1205]: the exterior walls (or
 * exterior stretches of walls, by their wall's id) whose outside faces the
 * eye (plan point). `inside` tells whether a plan point is inside the
 * building (in a room); a wall's outside is the side that is not.
 */
export function facingWalls(walls: { id: string; a: Vec2; b: Vec2; thickness: number }[], inside: (p: Vec2) => boolean, eye: Vec2): string[] {
  const out: string[] = [];
  for (const w of walls) {
    const { n, length } = lineFrame(w.a, w.b);
    if (length < 1e-6) continue;
    const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
    const off = w.thickness / 2 + 3;
    // The outward normal: away from the rooms.
    const outward = inside({ x: mid.x + n.x * off, y: mid.y + n.y * off }) ? { x: -n.x, y: -n.y } : n;
    if ((eye.x - mid.x) * outward.x + (eye.y - mid.y) * outward.y > w.thickness / 2) out.push(w.id);
  }
  return out;
}

export function bumpsWall(p0: Vec2, p1: Vec2, a: Vec2, b: Vec2, thickness: number, radius: number): boolean {
  const clear = thickness / 2 + radius;
  const d1 = segmentDistance(p1, a, b);
  if (d1 < clear && d1 < segmentDistance(p0, a, b) - 1e-6) return true;
  return segmentsCross(p0, p1, a, b);
}

/** Horizontal field of view (degrees) for a vertical one at an aspect ratio. */
export function horizontalFov(verticalDeg: number, aspect: number): number {
  const v = (verticalDeg * Math.PI) / 180;
  return (2 * Math.atan(Math.tan(v / 2) * aspect) * 180) / Math.PI;
}

/** Compass bearing in degrees (0 = up the screen, 90 = right) of a plan heading. */
export function headingToBearing(heading: number): number {
  const deg = (heading * 180) / Math.PI + 90;
  return Math.round((((deg % 360) + 360) % 360) * 1000) / 1000;
}

export function bearingToHeading(bearing: number): number {
  return ((bearing - 90) * Math.PI) / 180;
}

/**
 * Chief's Camera Angle of a plan direction: degrees counterclockwise from
 * the plan's +X axis, as every angle in Chief's dialogs (plan y runs down
 * the screen here, so up the screen is 90°).
 */
export function cameraAngleOf(dir: { x: number; y: number }): number {
  const a = (Math.atan2(-dir.y, dir.x) * 180) / Math.PI;
  return Math.round((((a % 360) + 360) % 360) * 1000) / 1000;
}

/** The plan direction (unit) of a Camera Angle. */
export function directionOfAngle(angle: number): { x: number; y: number } {
  const r = (angle * Math.PI) / 180;
  return { x: Math.cos(r), y: -Math.sin(r) };
}

/**
 * The orthographic view height that shows an axis-aligned box (world
 * min/max) centred on the view, looking along `dir` with `up`, at an aspect
 * ratio, with a margin factor.
 */
export function fitOrthoHeight(min: Vec3, max: Vec3, dir: Vec3, up: Vec3, aspect: number, margin = 1.1): number {
  const c = { x: (min.x + max.x) / 2, y: (min.y + max.y) / 2, z: (min.z + max.z) / 2 };
  const dl = Math.hypot(dir.x, dir.y, dir.z) || 1;
  const f = { x: dir.x / dl, y: dir.y / dl, z: dir.z / dl };
  // right = f x up, trueUp = right x f
  let r = { x: f.y * up.z - f.z * up.y, y: f.z * up.x - f.x * up.z, z: f.x * up.y - f.y * up.x };
  const rl = Math.hypot(r.x, r.y, r.z) || 1;
  r = { x: r.x / rl, y: r.y / rl, z: r.z / rl };
  const u = { x: r.y * f.z - r.z * f.y, y: r.z * f.x - r.x * f.z, z: r.x * f.y - r.y * f.x };
  let w = 0;
  let h = 0;
  for (const x of [min.x, max.x])
    for (const y of [min.y, max.y])
      for (const z of [min.z, max.z]) {
        const p = { x: x - c.x, y: y - c.y, z: z - c.z };
        w = Math.max(w, Math.abs(p.x * r.x + p.y * r.y + p.z * r.z));
        h = Math.max(h, Math.abs(p.x * u.x + p.y * u.y + p.z * u.z));
      }
  return Math.max(2 * h, (2 * w) / Math.max(aspect, 0.05)) * margin;
}

// ---------------------------------------------------------------------------
// Names and labels

/** Spreadsheet-style labels: A..Z, AA, AB... The first one not in use. */
export function nextLetterLabel(used: Iterable<string>): string {
  const set = new Set([...used].map((s) => s.toUpperCase()));
  for (let i = 0; i < 10000; i++) {
    let n = i;
    let s = '';
    do {
      s = String.fromCharCode(65 + (n % 26)) + s;
      n = Math.floor(n / 26) - 1;
    } while (n >= 0);
    if (!set.has(s)) return s;
  }
  return '?';
}

/** The first "base N" (N = 1, 2, ...) not in use. */
export function nextNumberedName(base: string, used: Iterable<string>): string {
  const set = new Set([...used].map((s) => s.toLowerCase()));
  for (let i = 1; ; i++) {
    const name = `${base} ${i}`;
    if (!set.has(name.toLowerCase())) return name;
  }
}

/** `name`, or "name (2)", "name (3)"... so names stay unique. */
export function uniqueName(name: string, used: Iterable<string>): string {
  const set = new Set([...used].map((s) => s.toLowerCase()));
  if (!set.has(name.toLowerCase())) return name;
  for (let i = 2; ; i++) {
    const n = `${name} (${i})`;
    if (!set.has(n.toLowerCase())) return n;
  }
}

/** mm:ss for durations in seconds. */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, '0')}`;
}
