import { describe, expect, it } from 'vitest';
import { DrawingBuilder, type PolyPrim, type Prim } from './drawing';
import { applyPlanStyle, INK, PAPER, STOCK } from './plan-style';

function plan(): Prim[] {
  const d = new DrawingBuilder();
  d.with({ layer: 'rooms', ref: { type: 'room', id: 'r1' }, pick: 0 }, () => d.rect(0, 0, 100, 100, { fill: STOCK.roomFill }));
  d.with({ layer: 'walls', ref: { type: 'wall', id: 'w1' }, pick: 1 }, () => d.rect(0, -3, 100, 6, { fill: '#3b3a36' }));
  d.with({ layer: 'walls', ref: { type: 'wall', id: 'w2' }, pick: 1 }, () => d.rect(-3, 0, 6, 100, { fill: '#3b3a36' }));
  d.with({ layer: 'wall-layers' }, () => {
    d.line({ x: 0, y: 0 }, { x: 100, y: 0 }, { color: STOCK.layerLine, width: 0.75 });
    d.rect(0, -3, 100, 2, { hatch: { spacing: 4, angle: 45, color: STOCK.layerHatch } });
  });
  d.with({ layer: 'doors', ref: { type: 'opening', id: 'o1' }, pick: 3 }, () => {
    d.line({ x: 40, y: 0 }, { x: 40, y: 36 }, { color: '#22211e', width: 1.5 });
    d.arc({ x: 40, y: 0 }, 36, 0, Math.PI / 2, { stroke: { color: '#22211e', width: 0.75, dash: [4, 3] } });
  });
  d.with({ layer: 'room-labels' }, () => d.text({ x: 50, y: 50 }, 'Kitchen', { color: '#2d2a24' }));
  d.with({ layer: 'objects', ref: { type: 'object', id: 'a' }, pick: 2 }, () => d.rect(60, 60, 20, 20, { fill: '#3b3a36' }));
  return d.prims;
}

describe('applyPlanStyle (Chief default plan look)', () => {
  it('draws walls as outlines then white paper, at the place of the first wall', () => {
    const out = applyPlanStyle(plan());
    const walls = out.filter((p) => p.layer === 'walls') as PolyPrim[];
    expect(walls).toHaveLength(4);
    // Outlines (2 px, no fill) for every wall first, then the fills.
    expect(walls[0].stroke).toEqual({ color: INK, width: 2 });
    expect(walls[0].fill).toBeUndefined();
    expect(walls[1].stroke?.color).toBe(INK);
    expect(walls[2].fill).toBe(PAPER);
    expect(walls[2].stroke).toBeUndefined();
    expect(walls[3].fill).toBe(PAPER);
    // Refs survive, so walls stay selectable.
    expect(walls.map((w) => w.ref?.id)).toEqual(['w1', 'w2', 'w1', 'w2']);
    // Order: the room before the walls, the wall layers after them.
    const layers = out.map((p) => p.layer);
    expect(layers.indexOf('rooms')).toBeLessThan(layers.indexOf('walls'));
    expect(layers.lastIndexOf('walls')).toBeLessThan(layers.indexOf('wall-layers'));
  });

  it('prints one outlined white polygon per wall piece', () => {
    const walls = applyPlanStyle(plan(), { print: true }).filter((p) => p.layer === 'walls') as PolyPrim[];
    expect(walls).toHaveLength(2);
    expect(walls[0]).toMatchObject({ fill: PAPER, stroke: { color: INK, width: 1 } });
  });

  it('keeps the solid fill when asked (Fill Wall Layers)', () => {
    const walls = applyPlanStyle(plan(), { wallFill: 'solid' }).filter((p) => p.layer === 'walls') as PolyPrim[];
    expect(walls).toHaveLength(2);
    expect(walls[0].fill).toBe('#3b3a36');
  });

  it('removes the stock room fill and inks labels, layer lines and door symbols', () => {
    const out = applyPlanStyle(plan());
    const room = out.find((p) => p.layer === 'rooms') as PolyPrim;
    expect(room.fill).toBeUndefined();
    expect(room.ref).toEqual({ type: 'room', id: 'r1' });
    const layerLine = out.find((p) => p.layer === 'wall-layers' && p.k === 'poly' && p.stroke) as PolyPrim;
    expect(layerLine.stroke).toMatchObject({ color: INK, width: 0.5 });
    const hatch = out.find((p) => p.layer === 'wall-layers' && p.k === 'poly' && p.hatch) as PolyPrim;
    expect(hatch.hatch?.color).not.toBe(STOCK.layerHatch);
    const label = out.find((p) => p.k === 'text');
    expect(label && label.k === 'text' && label.color).toBe(INK);
    const swing = out.find((p) => p.k === 'arc');
    expect(swing && swing.k === 'arc' && swing.stroke).toMatchObject({ color: INK, width: 0.5, dash: undefined });
  });

  it('leaves other layers and the input untouched', () => {
    const input = plan();
    const copy = JSON.parse(JSON.stringify(input));
    const out = applyPlanStyle(input);
    expect(JSON.parse(JSON.stringify(input))).toEqual(copy);
    const obj = out.find((p) => p.layer === 'objects') as PolyPrim;
    expect(obj.fill).toBe('#3b3a36');
  });
});
