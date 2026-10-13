// Picking order (rankHits / hitTest): nearest among equal priority, Chief's
// Snap Distance as a second, wider tolerance, rooms as background.

import { describe, expect, it } from 'vitest';
import { DrawingBuilder } from './drawing';
import { hitTest, primDistance, rankHits } from './render2d';

function scene(): DrawingBuilder {
  const d = new DrawingBuilder();
  d.with({ layer: 'rooms', ref: { type: 'room', id: 'r' }, pick: 0 }, () => d.rect(0, 0, 100, 100, { fill: '#eee' }));
  // Two lines of the same pick 3" apart; the second is drawn last.
  d.with({ layer: 'lines', ref: { type: 'line', id: 'a' }, pick: 2 }, () => d.line({ x: 0, y: 50 }, { x: 100, y: 50 }, { color: '#000' }));
  d.with({ layer: 'lines', ref: { type: 'line', id: 'b' }, pick: 2 }, () => d.line({ x: 0, y: 53 }, { x: 100, y: 53 }, { color: '#000' }));
  // A door-like object (higher pick) a little farther off.
  d.with({ layer: 'doors', ref: { type: 'opening', id: 'o' }, pick: 3 }, () => d.rect(40, 20, 20, 4, { fill: '#fff' }));
  return d;
}

describe('picking order', () => {
  const prims = scene().prims;
  const at = (x: number, y: number, tol = 2, near = tol): string | null => {
    const r = hitTest(prims, { x, y }, tol, 1, near)?.ref;
    return r ? `${r.type}:${r.id}` : null;
  };

  it('prefers the nearest of equal picks, not the one drawn last', () => {
    expect(at(50, 51)).toBe('line:a');
    expect(at(50, 52.5)).toBe('line:b');
  });

  it('within the Snap Distance takes the nearest selectable object over a room underneath', () => {
    expect(at(50, 60)).toBe('room:r');
    expect(at(50, 60, 2, 12)).toBe('line:b');
  });

  it('still prefers a higher pick within the direct tolerance', () => {
    // 1.5 from the door's edge and 1.5 from... nothing else: the door.
    expect(at(50, 25.5, 2, 12)).toBe('opening:o');
    // Directly on line a, with the door 26" away: the line.
    expect(at(50, 50, 2, 30)).toBe('line:a');
  });

  it('ranks every entity once, best first', () => {
    const refs = rankHits(prims, { x: 50, y: 51 }, 2, 1, 12).map((p) => `${p.ref!.type}:${p.ref!.id}`);
    expect(refs).toEqual(['line:a', 'line:b', 'room:r']);
  });

  it('measures distance to strokes, fills and boxes', () => {
    const d = new DrawingBuilder();
    d.line({ x: 0, y: 0 }, { x: 10, y: 0 }, { color: '#000' });
    d.rect(0, 10, 10, 10, { fill: '#000' });
    expect(primDistance(d.prims[0], { x: 5, y: 4 })).toBeCloseTo(3.5, 6);
    expect(primDistance(d.prims[1], { x: 5, y: 15 })).toBe(0);
    expect(primDistance(d.prims[1], { x: 13, y: 15 })).toBeCloseTo(3, 6);
  });
});
