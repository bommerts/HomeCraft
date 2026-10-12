// Plan symbols: camera icons with their field of view, section and elevation
// markers, and walkthrough paths. Drawn into the display list (so they hit-
// test, print and export like everything else).

import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { Vec3Like } from '../../core/shared';
import type { CameraView, SectionData, WalkPath } from './data';
import { isKeyFrame, pathTracks } from './keys';
import { catmullRom, horizontalFov, lineFrame, pointAtDistance, samplePath, sectionDirection } from './math';

export const INK = '#26303c';
export const MUTED = '#7d8a9c';
export const ACTIVE = '#e0552f';
export const PATH = '#7c3aed';
const CONE_FILL = 'rgba(47,125,225,0.07)';
const ACTIVE_FILL = 'rgba(224,85,47,0.09)';

/** Plan aspect used to show a camera's horizontal field of view. */
export const PLAN_ASPECT = 1.6;

const add = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x + b.x, y: a.y + b.y });
const mul = (a: Vec2, s: number): Vec2 => ({ x: a.x * s, y: a.y * s });

/** Symbol scale: real size in plan inches, but never smaller than ~16 px on screen. */
export function symbolScale(zoom: number): number {
  return Math.max(1.2, 22 / (18 * Math.max(zoom, 0.01)));
}

export interface CameraSymbol {
  position: Vec3Like;
  target: Vec3Like;
  fov: number;
  name?: string;
}

/**
 * A camera: body and lens at the eye, the field of view as a soft wedge
 * with dashed edges, and the dashed line of sight to the focal point.
 */
export function drawCamera(
  d: DrawingBuilder,
  cam: CameraSymbol,
  opts: { zoom: number; ref?: EntityRef | null; active?: boolean; label?: boolean; overview?: boolean; pick?: number },
): void {
  const s = symbolScale(opts.zoom);
  const p = { x: cam.position.x, y: cam.position.z };
  const dx = cam.target.x - cam.position.x;
  const dy = cam.target.z - cam.position.z;
  const dist = Math.hypot(dx, dy);
  const f = dist > 1e-6 ? { x: dx / dist, y: dy / dist } : { x: 1, y: 0 };
  const r = { x: -f.y, y: f.x };
  const color = opts.active ? ACTIVE : INK;
  const L = (lx: number, ly: number): Vec2 => add(add(p, mul(f, lx * s)), mul(r, ly * s));
  const heading = Math.atan2(f.y, f.x);
  const half = ((horizontalFov(cam.fov, PLAN_ASPECT) / 2) * Math.PI) / 180;
  const R = Math.max(36 * s, Math.min(dist || 120, opts.overview ? 240 * s : 480));

  // Field of view (not selectable, so clicks inside the cone reach the walls and rooms under it).
  d.with({ ref: null }, () => {
    // A soft wedge near the camera; the dashed field-of-view lines run on to the focal distance.
    const W = Math.min(R, 84 * s);
    const wedge: Vec2[] = [p];
    const n = 18;
    for (let i = 0; i <= n; i++) {
      const a = heading - half + (2 * half * i) / n;
      wedge.push(add(p, { x: Math.cos(a) * W, y: Math.sin(a) * W }));
    }
    d.polygon(wedge, { fill: opts.active ? ACTIVE_FILL : CONE_FILL });
    const e0 = add(p, { x: Math.cos(heading - half) * R, y: Math.sin(heading - half) * R });
    const e1 = add(p, { x: Math.cos(heading + half) * R, y: Math.sin(heading + half) * R });
    d.line(p, e0, { color: opts.active ? ACTIVE : MUTED, width: 0.75, dash: [6, 4] });
    d.line(p, e1, { color: opts.active ? ACTIVE : MUTED, width: 0.75, dash: [6, 4] });
  });
  d.with({ ref: opts.ref ?? null, pick: opts.pick ?? 4 }, () => {
    // Line of sight and focal point.
    if (dist > 6 * s) {
      const focal = { x: cam.target.x, y: cam.target.z };
      d.line(L(1, 0), focal, { color: opts.active ? ACTIVE : MUTED, width: 0.75, dash: [2, 3] });
      d.circle(focal, 2.5 * s, { stroke: { color, width: 1 }, fill: '#ffffff' });
    }
    // Body and lens.
    d.polygon([L(-19, -7), L(-6, -7), L(-6, 7), L(-19, 7)], { fill: opts.active ? '#fde8df' : '#ffffff', stroke: { color, width: 1.25 } });
    d.polygon([L(-6, -3), L(0, -5.5), L(0, 5.5), L(-6, 3)], { fill: color, stroke: { color, width: 1 } });
    // Viewfinder hump and a lens ring, so it reads as a camera at a glance.
    d.polygon([L(-16, -7), L(-16, -9.5), L(-11, -9.5), L(-11, -7)], { fill: opts.active ? '#fde8df' : '#ffffff', stroke: { color, width: 1 } });
    d.circle(L(-12.5, 0), 3.2 * s, { stroke: { color, width: 0.75 } });
    if (opts.label && cam.name) {
      // Behind the camera, running away from it, whichever way it points.
      const at = L(-22, 0);
      const align = f.x > 0.35 ? 'right' : f.x < -0.35 ? 'left' : 'center';
      const baseline = f.y > 0.35 ? 'bottom' : f.y < -0.35 ? 'top' : 'middle';
      d.text(at, cam.name, { size: 7 * s, color, bg: 'rgba(255,255,255,0.8)', align, baseline });
    }
  });
}

/** Section head: a circle with the label and a filled arrow toward the view. */
function sectionHead(d: DrawingBuilder, c: Vec2, dir: Vec2, label: string, R: number, color: string): void {
  const r = { x: -dir.y, y: dir.x };
  const tip = add(c, mul(dir, R * 1.85));
  d.polygon([add(c, mul(r, R)), tip, add(c, mul(r, -R))], { fill: color, stroke: { color, width: 1 } });
  d.circle(c, R, { fill: '#ffffff', stroke: { color, width: 1.25 } });
  d.text(c, label, { size: R * 1.05, bold: true, color });
}

/**
 * A cross-section line (dash-dot, with section heads at both ends pointing
 * the way it looks), or an elevation marker (a callout pointing at the
 * model on a light camera line) for elevations and wall elevations.
 */
export function drawSectionMarker(
  d: DrawingBuilder,
  sec: SectionData,
  opts: { zoom: number; kind: CameraView; label: string; ref?: EntityRef | null; active?: boolean; name?: string; preview?: boolean },
): void {
  const s = symbolScale(opts.zoom);
  const { u, length } = lineFrame(sec.a, sec.b);
  const dir = sectionDirection(sec.a, sec.b, sec.look);
  const color = opts.active ? ACTIVE : INK;
  const R = 9 * s;
  d.with({ ref: opts.ref ?? null, pick: 4 }, () => {
    if (opts.kind === 'section') {
      d.line(sec.a, sec.b, { color, width: 1.5, dash: [16, 4, 3, 4] });
      if (length > 0.5) {
        sectionHead(d, add(sec.a, mul(u, -R)), dir, opts.label, R, color);
        sectionHead(d, add(sec.b, mul(u, R)), dir, opts.label, R, color);
      }
      if (sec.backClip && sec.backClip > 0) {
        const off = mul(dir, sec.backClip);
        const a2 = add(sec.a, off);
        const b2 = add(sec.b, off);
        d.line(a2, b2, { color: opts.active ? ACTIVE : MUTED, width: 0.75, dash: [4, 3] });
        d.line(sec.a, a2, { color: opts.active ? ACTIVE : MUTED, width: 0.5, dash: [2, 3] });
        d.line(sec.b, b2, { color: opts.active ? ACTIVE : MUTED, width: 0.5, dash: [2, 3] });
      }
    } else {
      d.line(sec.a, sec.b, { color: opts.active ? ACTIVE : MUTED, width: 0.75, dash: [8, 4] });
      // Short ticks at the ends of the camera line.
      for (const e of [sec.a, sec.b]) d.line(add(e, mul(dir, -3 * s)), add(e, mul(dir, 3 * s)), { color: opts.active ? ACTIVE : MUTED, width: 0.75 });
      const m = { x: (sec.a.x + sec.b.x) / 2, y: (sec.a.y + sec.b.y) / 2 };
      sectionHead(d, add(m, mul(dir, -R * 0.4)), dir, opts.label, R, color);
    }
    if (opts.name && !opts.preview) {
      const m = { x: (sec.a.x + sec.b.x) / 2, y: (sec.a.y + sec.b.y) / 2 };
      const at = opts.kind === 'section' ? add(sec.b, mul(u, R * 2.6)) : add(m, mul(dir, -R * 2.4));
      d.text(at, opts.name, { size: 6 * s, color, align: opts.kind === 'section' ? (u.x >= 0 ? 'left' : 'right') : 'center', bg: 'rgba(255,255,255,0.75)' });
    }
  });
}

/** A walkthrough path: the smooth route with direction chevrons, a start dot and an end arrow. */
export function drawWalkPath(
  d: DrawingBuilder,
  path: Pick<WalkPath, 'points' | 'closed' | 'name'> & Partial<Pick<WalkPath, 'eyeHeight' | 'speed' | 'pitch' | 'focus'>>,
  opts: { zoom: number; ref?: EntityRef | null; active?: boolean; preview?: boolean },
): void {
  const s = symbolScale(opts.zoom);
  const color = opts.active ? ACTIVE : PATH;
  const pts = path.points;
  if (pts.length === 0) return;
  d.with({ ref: opts.ref ?? null, pick: 4 }, () => {
    if (pts.length >= 2) {
      const curve = catmullRom(pts, { closed: !!path.closed, step: 6 });
      d.poly(curve, { stroke: { color, width: 1.5, dash: opts.preview ? [6, 4] : undefined } });
      const sampled = samplePath(pts, { closed: !!path.closed, step: 6 });
      const every = Math.max(48, 60 * s);
      const c = 4.5 * s;
      for (let dd = every; dd < sampled.length - every * 0.4; dd += every) {
        const { p, tangent } = pointAtDistance(sampled, dd);
        const n = { x: -tangent.y, y: tangent.x };
        const back = add(p, mul(tangent, -c));
        d.poly([add(back, mul(n, c)), p, add(back, mul(n, -c))], { stroke: { color, width: 1.25 } });
      }
      if (!path.closed) {
        const end = pointAtDistance(sampled, sampled.length);
        const n = { x: -end.tangent.y, y: end.tangent.x };
        const tip = end.p;
        const base = add(tip, mul(end.tangent, -9 * s));
        d.polygon([add(base, mul(n, 4 * s)), tip, add(base, mul(n, -4 * s))], { fill: color, stroke: { color, width: 1 } });
      }
    }
    d.circle(pts[0], 3.5 * s, { fill: color, stroke: { color: '#ffffff', width: 1 } });
    for (let i = 1; i < pts.length; i++) d.circle(pts[i], 1.8 * s, { fill: '#ffffff', stroke: { color, width: 0.75 } });
    if (pts.length >= 2 && !path.focus && pts.some((p) => isKeyFrame(p.key))) drawKeyFrames(d, path, s, color);
    if (path.name && !opts.preview) d.text({ x: pts[0].x, y: pts[0].y - 9 * s }, path.name, { size: 6 * s, color, bg: 'rgba(255,255,255,0.75)' });
  });
}

/**
 * Key frames [M p.1268]: a small camera on the path at each key frame,
 * pointed along its Camera Angle (relative to the path), with its number.
 */
function drawKeyFrames(d: DrawingBuilder, path: Pick<WalkPath, 'points' | 'closed'> & Partial<Pick<WalkPath, 'eyeHeight' | 'speed' | 'pitch'>>, s: number, color: string): void {
  const sampled = samplePath(path.points, { closed: !!path.closed, step: 6 });
  if (sampled.length <= 0) return;
  const tracks = pathTracks({ points: path.points, eyeHeight: path.eyeHeight ?? 60, speed: path.speed ?? 36, pitch: path.pitch, closed: path.closed }, sampled);
  path.points.forEach((pt, i) => {
    if (!isKeyFrame(pt.key)) return;
    const at = tracks.frameDists[i] ?? 0;
    const { tangent } = pointAtDistance(sampled, Math.min(at + 0.5, sampled.length));
    // Counterclockwise in plan is clockwise in these y-down coordinates.
    const a = Math.atan2(tangent.y, tangent.x) - ((tracks.angle(at) * Math.PI) / 180);
    const f = { x: Math.cos(a), y: Math.sin(a) };
    const r = { x: -f.y, y: f.x };
    const L = (lx: number, ly: number): Vec2 => add(add(pt, mul(f, lx * s)), mul(r, ly * s));
    d.polygon([L(-7, -3.5), L(0, -3.5), L(0, 3.5), L(-7, 3.5)], { fill: '#ffffff', stroke: { color, width: 1 } });
    d.polygon([L(0, -1.5), L(3.5, -3), L(3.5, 3), L(0, 1.5)], { fill: color, stroke: { color, width: 0.75 } });
    d.text(L(-3.5, 0), String(i + 1), { size: 4.2 * s, color, bold: true });
  });
}
