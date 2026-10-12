import { describe, expect, it } from 'vitest';
import {
  addKeyFrameAt,
  cleanKey,
  controlDistances,
  distanceAtTime,
  isKeyFrame,
  keyAt,
  keyTrack,
  nearestOnPath,
  pathDuration,
  pathTracks,
  stepTrack,
  unwrapDegrees,
  type KeyedPath,
} from './keys';
import { samplePath } from './math';

// A straight path 0 → 120 → 240 (inches) along x, 12"/s by default.
const straight = (keys: KeyedPath['points'][number]['key'][] = []): KeyedPath => ({
  points: [0, 120, 240].map((x, i) => ({ x, y: 0, key: keys[i] })),
  eyeHeight: 60,
  speed: 12,
});

describe('walkthrough key frames', () => {
  it('finds each control point along the spline', () => {
    const p = straight();
    const s = samplePath(p.points, { step: 3 });
    expect(controlDistances(p.points, s)).toEqual([0, 120, 240]);
  });

  it('keeps the path’s own settings when there are no key frames', () => {
    const p = straight();
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    expect(t.eyeHeight(50)).toBe(60);
    expect(t.pitch(50)).toBe(0);
    expect(t.angle(50)).toBe(0);
    expect(t.duration).toBeCloseTo(20, 6);
    expect(t.frameTimes.map((x) => Math.round(x * 1000) / 1000)).toEqual([0, 10, 20]);
    expect(pathDuration(p)).toBeCloseTo(20, 6);
  });

  it('changes height, tilt and angle smoothly between key frames', () => {
    const p = straight([undefined, { eyeHeight: 120, pitch: -20, angle: 90 }]);
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    expect(t.eyeHeight(0)).toBe(60);
    expect(t.eyeHeight(60)).toBeCloseTo(90, 6);
    expect(t.eyeHeight(120)).toBeCloseTo(120, 6);
    // The end of an open path is the path's own setting again.
    expect(t.eyeHeight(240)).toBeCloseTo(60, 6);
    expect(t.pitch(60)).toBeCloseTo(-10, 6);
    expect(t.angle(180)).toBeCloseTo(45, 6);
  });

  it('a closed loop ends as it starts', () => {
    const track = keyTrack([0, 100], 200, [30, 50], 0, true);
    expect(track(0)).toBe(30);
    expect(track(100)).toBe(50);
    expect(track(150)).toBeCloseTo(40, 6);
    expect(track(200)).toBe(30);
  });

  it('holds Speed After until the next key frame that sets a speed', () => {
    const step = stepTrack([0, 120, 240], [undefined, 24, undefined], 12);
    expect(step(0)).toBe(12);
    expect(step(119)).toBe(12);
    expect(step(120)).toBe(24);
    expect(step(239)).toBe(24);
    const p = straight([undefined, { speed: 24 }]);
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    // 120" at 12"/s, then 120" at 24"/s.
    expect(t.duration).toBeCloseTo(15, 6);
    expect(t.frameTimes[1]).toBeCloseTo(10, 6);
    expect(distanceAtTime(t, 5)).toBeCloseTo(60, 6);
    expect(distanceAtTime(t, 12.5)).toBeCloseTo(180, 6);
  });

  it('pauses at a Pause Key Frame, holding the camera where it is', () => {
    const p = straight([undefined, { pause: 3 }]);
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    expect(t.duration).toBeCloseTo(23, 6);
    expect(distanceAtTime(t, 10)).toBeCloseTo(120, 6);
    expect(distanceAtTime(t, 11.5)).toBeCloseTo(120, 6);
    expect(distanceAtTime(t, 13)).toBeCloseTo(120, 6);
    expect(distanceAtTime(t, 18)).toBeCloseTo(180, 6);
    expect(distanceAtTime(t, 99)).toBeCloseTo(240, 6);
    expect(distanceAtTime(t, -1)).toBe(0);
  });

  it('turns the short way round between camera angles', () => {
    expect(unwrapDegrees([undefined, 170, -170, undefined, 90])).toEqual([undefined, 170, 190, undefined, 90]);
    const p = straight([{ angle: 170 }, undefined, { angle: -170 }]);
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    expect(t.angle(120)).toBeCloseTo(180, 6);
  });

  it('gives a new key frame the camera’s settings where it is added', () => {
    const p = straight([undefined, { eyeHeight: 120, angle: 30 }]);
    const t = pathTracks(p, samplePath(p.points, { step: 3 }));
    expect(keyAt(t, 60)).toEqual({ eyeHeight: 90, pitch: 0, angle: 15, speed: 12 });
  });

  it('reads only clean key frames from a file', () => {
    expect(cleanKey(null)).toBeUndefined();
    expect(cleanKey({})).toBeUndefined();
    expect(cleanKey({ eyeHeight: '72', pitch: 'x', speed: -4, pause: 0, junk: 3 })).toEqual({ eyeHeight: 72 });
    expect(isKeyFrame({ angle: 0 })).toBe(true);
    expect(isKeyFrame({})).toBe(false);
  });
});

describe('Add Key Frame', () => {
  it('adds a key frame with the camera’s settings where the path is clicked', () => {
    const p = straight([undefined, { eyeHeight: 120 }]);
    const r = addKeyFrameAt(p, { x: 60, y: 8 });
    expect(r.index).toBe(1);
    expect(r.points).toHaveLength(4);
    expect(r.points[1]).toMatchObject({ x: 60, y: 0, key: { eyeHeight: 90, angle: 0, pitch: 0, speed: 12 } });
    // The other points keep their key frames, and the path itself is unchanged.
    expect(r.points[2].key).toEqual({ eyeHeight: 120 });
    expect(p.points).toHaveLength(3);
  });

  it('makes a clicked point a key frame, keeping what it sets', () => {
    const p = straight([undefined, { speed: 24 }]);
    const r = addKeyFrameAt(p, { x: 122, y: 3 });
    expect(r.index).toBe(1);
    expect(r.points).toHaveLength(3);
    expect(r.points[1].key).toEqual({ eyeHeight: 60, pitch: 0, angle: 0, speed: 24 });
  });

  it('finds the nearest place on the path', () => {
    const s = samplePath(straight().points, { step: 3 });
    const n = nearestOnPath(s, { x: 100, y: -20 });
    expect(n.s).toBeCloseTo(100, 6);
    expect(n.distance).toBeCloseTo(20, 6);
  });
});
