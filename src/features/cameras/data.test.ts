import { describe, expect, it } from 'vitest';
import type { SavedCamera } from '../../core/shared';
import { onAllFloors, toolLabel } from './data';
import { bitrateFor, videoFileName, videoSize } from './record';

const cam = (over: Partial<SavedCamera>): SavedCamera => ({ id: 'c', name: 'C', kind: 'perspective', position: { x: 0, y: 60, z: 0 }, target: { x: 100, y: 60, z: 0 }, fov: 55, ...over });

describe('camera tools', () => {
  it('names the tool that made each view, as its specification dialog does', () => {
    expect(toolLabel(cam({ view: 'camera' }))).toBe('Full Camera');
    expect(toolLabel(cam({ view: 'floor-overview' }))).toBe('Perspective Floor Overview');
    expect(toolLabel(cam({ view: 'floor-overview', kind: 'orthographic' }))).toBe('Orthographic Floor Overview');
    expect(toolLabel(cam({ kind: 'orthographic' }))).toBe('Orthographic Full Overview');
    expect(toolLabel(cam({ view: 'section', kind: 'orthographic' }))).toBe('Cross Section/Elevation');
    expect(toolLabel(cam({ view: 'section', kind: 'orthographic', backClipped: true }))).toBe('Back Clipped Cross Section');
    expect(toolLabel(cam({ view: 'wall-elevation', kind: 'orthographic' }))).toBe('Wall Elevation');
  });

  it('shows sections on every floor and cameras on their own, unless set otherwise', () => {
    expect(onAllFloors(cam({ view: 'section' }))).toBe(true);
    expect(onAllFloors(cam({ view: 'camera' }))).toBe(false);
    expect(onAllFloors(cam({ view: 'wall-elevation' }))).toBe(false);
    expect(onAllFloors(cam({ view: 'camera', allFloors: true }))).toBe(true);
    expect(onAllFloors(cam({ view: 'section', allFloors: false }))).toBe(false);
  });
});

describe('walkthrough video options', () => {
  it('uses fixed sizes or the view size rounded down to even pixels', () => {
    expect(videoSize('1080p', 801, 601)).toEqual([1920, 1080]);
    expect(videoSize('2160p', 801, 601)).toEqual([3840, 2160]);
    expect(videoSize('view', 801, 601)).toEqual([800, 600]);
  });

  it('scales the bit rate with size, frame rate and quality', () => {
    const hd = bitrateFor(1920, 1080, 30, 'high');
    expect(hd).toBeGreaterThan(5_000_000);
    expect(hd).toBeLessThan(10_000_000);
    expect(bitrateFor(1920, 1080, 60, 'high')).toBeGreaterThan(hd);
    expect(bitrateFor(1920, 1080, 30, 'low')).toBeLessThan(hd);
    expect(bitrateFor(16, 16, 24, 'low')).toBe(1_000_000);
  });

  it('makes file names a file system accepts', () => {
    expect(videoFileName('House: Path 1', 'mp4')).toBe('House- Path 1.mp4');
  });
});
