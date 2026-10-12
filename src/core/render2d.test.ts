import { describe, expect, it } from 'vitest';
import { DrawingBuilder } from './drawing';
import { hitTest, primHit, primsInRect, refsCenter } from './render2d';

function scene(): DrawingBuilder {
  const d = new DrawingBuilder();
  // A room fill (pick 0) under everything.
  d.with({ layer: 'rooms', ref: { type: 'room', id: 'r1' }, pick: 0 }, () => d.rect(0, 0, 200, 200, { fill: '#eee' }));
  // A wall along the top (pick 1).
  d.with({ layer: 'walls', ref: { type: 'wall', id: 'w1' }, pick: 1 }, () => d.rect(0, -3, 200, 6, { fill: '#333' }));
  // A door in that wall (pick 3), drawn before an object to test priority over draw order.
  d.with({ layer: 'doors', ref: { type: 'opening', id: 'o1' }, pick: 3 }, () => d.rect(80, -3, 36, 6, { fill: 'transparent' }));
  // Two overlapping objects with the same pick: the later one wins.
  d.with({ layer: 'objects', ref: { type: 'object', id: 'a' }, pick: 2 }, () => d.rect(50, 50, 40, 40, { fill: '#fff' }));
  d.with({ layer: 'objects', ref: { type: 'object', id: 'b' }, pick: 2 }, () => d.rect(70, 70, 40, 40, { fill: '#fff' }));
  // An open polyline and an arc.
  d.with({ layer: 'lines', ref: { type: 'line', id: 'l1' }, pick: 2 }, () => d.line({ x: 150, y: 150 }, { x: 190, y: 150 }, { color: '#000' }));
  d.with({ layer: 'lines', ref: { type: 'arc', id: 'c1' }, pick: 2 }, () => d.arc({ x: 150, y: 50 }, 20, 0, Math.PI / 2, { stroke: { color: '#000' }, ccw: true }));
  // Text without a ref is never hit.
  d.text({ x: 100, y: 120 }, 'Living', { size: 9 });
  return d;
}

describe('hitTest', () => {
  const prims = scene().prims;
  const at = (x: number, y: number) => hitTest(prims, { x, y }, 2)?.ref ?? null;

  it('prefers the highest pick', () => {
    expect(at(90, 0)).toEqual({ type: 'opening', id: 'o1' });
    expect(at(20, 0)).toEqual({ type: 'wall', id: 'w1' });
  });
  it('falls back to the room underneath', () => {
    expect(at(20, 150)).toEqual({ type: 'room', id: 'r1' });
  });
  it('takes the last drawn of equal picks', () => {
    expect(at(80, 80)).toEqual({ type: 'object', id: 'b' });
    expect(at(55, 55)).toEqual({ type: 'object', id: 'a' });
  });
  it('hits open lines within tolerance only', () => {
    expect(at(170, 151)).toEqual({ type: 'line', id: 'l1' });
    expect(at(170, 156)).toEqual({ type: 'room', id: 'r1' });
  });
  it('hits arcs on their sweep', () => {
    // ccw from 0 to 90° in x/y: from (170,50) round to (150,70).
    expect(at(150 + 20 * Math.cos(Math.PI / 4), 50 + 20 * Math.sin(Math.PI / 4))).toEqual({ type: 'arc', id: 'c1' });
    // The opposite side is not on the arc.
    expect(at(130, 50)).toEqual({ type: 'room', id: 'r1' });
  });
  it('returns null outside everything', () => {
    expect(at(500, 500)).toBeNull();
  });
  it('hits text by its box', () => {
    const d = new DrawingBuilder();
    d.with({ ref: { type: 'label', id: 't' } }, () => d.text({ x: 0, y: 0 }, 'Hello', { size: 10 }));
    expect(primHit(d.prims[0], { x: 10, y: 2 }, 0)).toBe(true);
    expect(primHit(d.prims[0], { x: 40, y: 2 }, 0)).toBe(false);
  });
});

describe('primsInRect', () => {
  const prims = scene().prims;
  it('window mode takes entities entirely inside', () => {
    const refs = primsInRect(prims, { minX: 45, minY: 45, maxX: 95, maxY: 95 }, 'window');
    expect(refs).toEqual([{ type: 'object', id: 'a' }]);
  });
  it('crossing mode takes entities touching the rectangle', () => {
    const refs = primsInRect(prims, { minX: 85, minY: 85, maxX: 95, maxY: 95 }, 'crossing');
    expect(refs).toContainEqual({ type: 'object', id: 'a' });
    expect(refs).toContainEqual({ type: 'object', id: 'b' });
    expect(refs).toContainEqual({ type: 'room', id: 'r1' });
    expect(refs).not.toContainEqual({ type: 'wall', id: 'w1' });
  });
  it('crossing catches a line passing through without endpoints inside', () => {
    const refs = primsInRect(prims, { minX: 160, minY: 140, maxX: 170, maxY: 160 }, 'crossing');
    expect(refs).toContainEqual({ type: 'line', id: 'l1' });
  });
  it('finds the center of a selection', () => {
    expect(refsCenter(prims, [{ type: 'object', id: 'a' }])).toEqual({ x: 70, y: 70 });
  });
});
