import { describe, expect, it } from 'vitest';
import { lockAxis, noteDistance, noteFrame, snapNote, viewX } from './notes';

describe('section view annotations', () => {
  it('runs view x to the right on screen whichever way the section looks', () => {
    // A cut line along +x looking along its right normal (+y, down the plan): screen right is -x.
    const sec = { a: { x: 0, y: 0 }, b: { x: 100, y: 0 }, look: 1 as const };
    expect(noteFrame(sec).right.x).toBeCloseTo(-1);
    expect(viewX(sec, 30)).toBeCloseTo(-30);
    const flipped = { ...sec, look: -1 as const };
    expect(viewX(flipped, 30)).toBeCloseTo(30);
  });

  it('keeps dimensions and lines level or plumb unless Shift is held', () => {
    expect(lockAxis({ x: 0, y: 0 }, { x: 100, y: 7 }, false)).toEqual({ x: 100, y: 0 });
    expect(lockAxis({ x: 0, y: 0 }, { x: 6, y: 96 }, false)).toEqual({ x: 0, y: 96 });
    expect(lockAxis({ x: 0, y: 0 }, { x: 60, y: 60 }, false)).toEqual({ x: 60, y: 60 });
    expect(lockAxis({ x: 0, y: 0 }, { x: 100, y: 7 }, true)).toEqual({ x: 100, y: 7 });
  });

  it('snaps to cut corners nearby, else to whole inches', () => {
    expect(snapNote({ x: 10.4, y: 95.7 }, [{ x: 10, y: 96 }], 2)).toEqual({ x: 10, y: 96 });
    expect(snapNote({ x: 10.4, y: 95.7 }, [{ x: 40, y: 96 }], 2)).toEqual({ x: 10, y: 96 });
    expect(snapNote({ x: 10.6, y: 90.2 }, [], 2)).toEqual({ x: 11, y: 90 });
  });

  it('measures how close the pointer is to a note', () => {
    const line = { id: 'l', kind: 'line' as const, a: { x: 0, y: 0 }, b: { x: 100, y: 0 } };
    expect(noteDistance(line, { x: 50, y: 3 })).toBeCloseTo(3);
    const text = { id: 't', kind: 'text' as const, a: { x: 0, y: 0 }, text: 'ATTIC' };
    expect(noteDistance(text, { x: 1, y: 4 })).toBe(0);
    expect(noteDistance(text, { x: 1, y: 40 })).toBeGreaterThan(20);
  });
});
