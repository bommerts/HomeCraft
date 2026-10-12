// Walkthrough path key frames [M p.1268–1271]: a path point can set the
// camera's height above the floor, tilt, camera angle (relative to the path)
// and the speed after it, and can pause the walkthrough. Height, tilt and
// angle change smoothly (linearly by distance) from one key frame to the
// next; Speed After holds until the next key frame that sets one. The start
// and end of the path are key frames with the path's own settings unless
// they set their own. Pure maths, so it is unit-tested.

import type { Vec2 } from '../../core/geometry';
import { samplePath, type SampledPath } from './math';

export interface KeyFrame {
  /** Height above the floor, inches. */
  eyeHeight?: number;
  /** Tilt, degrees (negative looks down). */
  pitch?: number;
  /** Camera angle relative to the direction of the path, degrees (counterclockwise, as Chief's angles). */
  angle?: number;
  /** Speed After: inches per second from here to the next key frame that sets a speed. */
  speed?: number;
  /** Pause Key Frame: seconds the walkthrough stops here. */
  pause?: number;
}

export type KeyName = keyof KeyFrame;

/** The settings a key frame can hold, in the order the file and the dialog list them. */
export const KEY_NAMES: readonly KeyName[] = ['eyeHeight', 'pitch', 'angle', 'speed', 'pause'];

/** Does this point set anything? */
export function isKeyFrame(key: KeyFrame | undefined): boolean {
  return !!key && KEY_NAMES.some((n) => typeof key[n] === 'number' && Number.isFinite(key[n]));
}

/** A key frame read from a file: only finite numbers it knows (undefined when nothing is left). */
export function cleanKey(raw: unknown): KeyFrame | undefined {
  if (!raw || typeof raw !== 'object') return undefined;
  const k: KeyFrame = {};
  for (const name of KEY_NAMES) {
    const v = (raw as Record<string, unknown>)[name];
    if (v === undefined || v === null || v === '') continue;
    const n = Number(v);
    if (!Number.isFinite(n)) continue;
    if ((name === 'speed' || name === 'pause') && n <= 0) continue;
    k[name] = n;
  }
  return isKeyFrame(k) ? k : undefined;
}

/**
 * Index into the sampled spline of each control point (the spline passes
 * through them in order). A point the spline dropped as a duplicate gets the
 * index of the one before it.
 */
export function controlIndices(points: Vec2[], sampled: SampledPath): number[] {
  const out: number[] = [];
  let j = 0;
  for (const p of points) {
    let found = -1;
    for (let i = j; i < sampled.pts.length; i++) {
      const q = sampled.pts[i];
      if (Math.abs(q.x - p.x) < 1e-6 && Math.abs(q.y - p.y) < 1e-6) {
        found = i;
        break;
      }
    }
    if (found < 0) {
      out.push(out.length ? out[out.length - 1] : 0);
      continue;
    }
    out.push(found);
    // The next point is searched for after this one (a loop's last point may equal its first).
    j = found + 1 < sampled.pts.length ? found + 1 : found;
  }
  return out;
}

/** Distances along the sampled spline of each control point. */
export function controlDistances(points: Vec2[], sampled: SampledPath): number[] {
  return controlIndices(points, sampled).map((i) => sampled.cum[i] ?? 0);
}

/**
 * A value along the path: linear between key frames, the path's own value
 * at its ends unless they are key frames (a closed loop ends as it starts).
 */
export function keyTrack(dist: number[], length: number, values: (number | undefined)[], fallback: number, closed = false): (s: number) => number {
  const keys: [number, number][] = [];
  dist.forEach((d, i) => {
    const v = values[i];
    if (typeof v === 'number' && Number.isFinite(v)) keys.push([d, v]);
  });
  if (!keys.length) return () => fallback;
  const startValue = keys[0][0] <= 1e-6 ? keys[0][1] : fallback;
  if (keys[0][0] > 1e-6) keys.unshift([0, fallback]);
  if (keys[keys.length - 1][0] < length - 1e-6) keys.push([length, closed ? startValue : fallback]);
  return (s: number): number => {
    if (s <= keys[0][0]) return keys[0][1];
    for (let i = 1; i < keys.length; i++) {
      const [d1, v1] = keys[i];
      if (s <= d1) {
        const [d0, v0] = keys[i - 1];
        const f = d1 - d0 > 1e-9 ? (s - d0) / (d1 - d0) : 1;
        return v0 + (v1 - v0) * f;
      }
    }
    return keys[keys.length - 1][1];
  };
}

/** A value that holds from each key frame to the next one that sets it (Speed After). */
export function stepTrack(dist: number[], values: (number | undefined)[], fallback: number): (s: number) => number {
  const keys: [number, number][] = [];
  dist.forEach((d, i) => {
    const v = values[i];
    if (typeof v === 'number' && Number.isFinite(v)) keys.push([d, v]);
  });
  return (s: number): number => {
    let v = fallback;
    for (const [d, value] of keys) {
      if (d <= s + 1e-9) v = value;
      else break;
    }
    return v;
  };
}

/**
 * Angles in degrees made continuous from one key frame to the next, so the
 * camera turns the short way round (170° then -170° is a 20° turn).
 */
export function unwrapDegrees(values: (number | undefined)[], start = 0): (number | undefined)[] {
  let prev = start;
  return values.map((v) => {
    if (typeof v !== 'number' || !Number.isFinite(v)) return v;
    let a = v;
    while (a - prev > 180) a -= 360;
    while (a - prev < -180) a += 360;
    prev = a;
    return a;
  });
}

/** Everything playback needs from a path's key frames. */
export interface PathTracks {
  eyeHeight(s: number): number;
  pitch(s: number): number;
  angle(s: number): number;
  /** Speed (inches per second) at distance s. */
  speed(s: number): number;
  /** Time knots (seconds) and the distance reached at each; a pause holds the distance. */
  times: number[];
  dists: number[];
  /** Seconds at which the camera reaches each control point (before any pause there). */
  frameTimes: number[];
  /** Distance along the spline of each control point. */
  frameDists: number[];
  /** Seconds for the whole path (one lap of a loop). */
  duration: number;
}

export interface KeyedPath {
  points: (Vec2 & { key?: KeyFrame })[];
  eyeHeight: number;
  pitch?: number;
  speed: number;
  closed?: boolean;
}

export function pathTracks(path: KeyedPath, sampled: SampledPath): PathTracks {
  const idx = controlIndices(path.points, sampled);
  const dist = idx.map((i) => sampled.cum[i] ?? 0);
  const closed = sampled.closed;
  const values = (name: KeyName): (number | undefined)[] => path.points.map((p) => p.key?.[name]);
  const track = (name: KeyName, fallback: number, vals = values(name)): ((s: number) => number) => keyTrack(dist, sampled.length, vals, fallback, closed);
  const speed = stepTrack(
    dist,
    values('speed').map((v) => (typeof v === 'number' && v > 0 ? v : undefined)),
    Math.max(path.speed, 1),
  );
  // Pauses, by the sample they happen at (several points on one sample add up).
  const pauses = new Map<number, number>();
  path.points.forEach((p, i) => {
    const sec = p.key?.pause;
    if (typeof sec === 'number' && sec > 0) pauses.set(idx[i], (pauses.get(idx[i]) ?? 0) + sec);
  });
  const times: number[] = [];
  const dists: number[] = [];
  const arrive: number[] = [];
  let t = 0;
  for (let i = 0; i < sampled.pts.length; i++) {
    if (i > 0) {
      const ds = sampled.cum[i] - sampled.cum[i - 1];
      // Speed After a key frame applies from that point on.
      const v = Math.max(1, speed(sampled.cum[i - 1]));
      t += ds / v;
    }
    arrive.push(t);
    times.push(t);
    dists.push(sampled.cum[i]);
    // A loop's closing sample is its start again: the start's pause happens once, at the start.
    const pause = closed && i === sampled.pts.length - 1 && i > 0 ? 0 : pauses.get(i) ?? 0;
    if (pause > 0) {
      t += pause;
      times.push(t);
      dists.push(sampled.cum[i]);
    }
  }
  const frameTimes = idx.map((i, k) => (closed && k === path.points.length - 1 && i === sampled.pts.length - 1 ? t : arrive[i] ?? 0));
  return {
    eyeHeight: track('eyeHeight', path.eyeHeight),
    pitch: track('pitch', path.pitch ?? 0),
    angle: track('angle', 0, unwrapDegrees(values('angle'))),
    speed,
    times,
    dists,
    frameTimes,
    frameDists: dist,
    duration: t,
  };
}

/** Seconds a walkthrough path takes (its key frames' speeds and pauses included). */
export function pathDuration(path: KeyedPath): number {
  const sampled = samplePath(path.points, { closed: !!path.closed, step: 3 });
  return pathTracks(path, sampled).duration;
}

/** Distance along the path reached at time t (clamped to the path; a pause holds it). */
export function distanceAtTime(tracks: Pick<PathTracks, 'times' | 'dists'>, t: number): number {
  const { times, dists } = tracks;
  const n = times.length;
  if (!n) return 0;
  if (n < 2 || t <= times[0]) return dists[0];
  if (t >= times[n - 1]) return dists[n - 1];
  let lo = 0;
  let hi = n - 1;
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (times[mid] <= t) lo = mid;
    else hi = mid;
  }
  const f = times[hi] - times[lo] > 1e-12 ? (t - times[lo]) / (times[hi] - times[lo]) : 0;
  return dists[lo] + (dists[hi] - dists[lo]) * f;
}

/** The settings a new key frame gets where it is added: what the camera has there now [M p.1268]. */
export function keyAt(tracks: PathTracks, s: number): Required<Omit<KeyFrame, 'pause'>> {
  const r = (v: number, k = 100): number => Math.round(v * k) / k;
  return { eyeHeight: r(tracks.eyeHeight(s)), pitch: r(tracks.pitch(s), 10), angle: r(tracks.angle(s), 10), speed: r(tracks.speed(s)) };
}

/** Nearest place on a path to a plan point: distance along it, the spline point and how far away it is. */
export function nearestOnPath(sampled: SampledPath, p: Vec2): { s: number; at: Vec2; distance: number } {
  const pts = sampled.pts;
  if (!pts.length) return { s: 0, at: { x: 0, y: 0 }, distance: Infinity };
  let best = { s: 0, at: { ...pts[0] }, distance: Math.hypot(p.x - pts[0].x, p.y - pts[0].y) };
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const L2 = dx * dx + dy * dy;
    const t = L2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / L2)) : 0;
    const q = { x: a.x + dx * t, y: a.y + dy * t };
    const dist = Math.hypot(p.x - q.x, p.y - q.y);
    if (dist < best.distance) best = { s: sampled.cum[i] + (sampled.cum[i + 1] - sampled.cum[i]) * t, at: q, distance: dist };
  }
  return best;
}

/**
 * Add Key Frame [M p.1268]: a key frame where `p` falls on the path, with
 * the height, angles and speed the camera has there. A click within `snap`
 * inches (along the path) of a point makes that point a key frame, keeping
 * what it already sets; elsewhere a point is added to the path. Returns the
 * new point list and the frame's index.
 */
export function addKeyFrameAt<P extends KeyedPath>(path: P, p: Vec2, snap = 6): { points: P['points']; index: number } {
  const sampled = samplePath(path.points, { closed: !!path.closed, step: 3 });
  const tracks = pathTracks(path, sampled);
  const near = nearestOnPath(sampled, p);
  const points = path.points.map((q) => {
    const c = { ...q };
    if (q.key) c.key = { ...q.key };
    return c;
  });
  const key = keyAt(tracks, near.s);
  let onPoint = -1;
  let bestGap = snap;
  tracks.frameDists.forEach((d, i) => {
    const gap = Math.abs(d - near.s);
    if (gap <= bestGap) {
      bestGap = gap;
      onPoint = i;
    }
  });
  if (onPoint >= 0) {
    points[onPoint].key = { ...key, ...(points[onPoint].key ?? {}) };
    return { points, index: onPoint };
  }
  // A new point after the last control point before the click.
  let after = 0;
  tracks.frameDists.forEach((d, i) => {
    if (d <= near.s) after = i;
  });
  points.splice(after + 1, 0, { x: Math.round(near.at.x * 1000) / 1000, y: Math.round(near.at.y * 1000) / 1000, key });
  return { points, index: after + 1 };
}
