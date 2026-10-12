import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, PlanStore } from '../../core/model';
import { entityTypes } from '../../core/registry';
import { blockPoint, explodeBlock, findBlock, makeBlock, placeShape, type CadBlock } from './blocks';
import type { CadShape } from './types';
import './data';

const close = (p: Vec2, q: Vec2): void => {
  expect(p.x).toBeCloseTo(q.x, 3);
  expect(p.y).toBeCloseTo(q.y, 3);
};

function plan(): PlanStore {
  const d = emptyPlan();
  d.cadShapes = [
    { id: 'l', levelId: 'L1', kind: 'line', pts: [{ x: 0, y: 0 }, { x: 40, y: 0 }], color: '#ff0000' },
    { id: 'c', levelId: 'L1', kind: 'circle', pts: [{ x: 40, y: 20 }], r: 10 },
    { id: 'x', levelId: 'L1', kind: 'line', pts: [{ x: 0, y: 100 }, { x: 10, y: 100 }] },
  ];
  d.annotations = [{ kind: 'text', id: 't', levelId: 'L1', at: { x: 0, y: 30 }, text: 'DETAIL', size: 6 }];
  const s = new PlanStore();
  s.load(d);
  return s;
}

describe('CAD blocks', () => {
  it('Make CAD Block groups CAD and text around their centre; Explode gives them back', () => {
    const store = plan();
    let id: string | null = null;
    store.commit((d) => (id = makeBlock(d, ['l', 'c'], ['t'], 'L1')));
    const d = store.data;
    expect(d.cadShapes!.map((s) => s.id)).toEqual(['x']);
    expect(d.annotations).toHaveLength(0);
    const b = findBlock(d, id!)!;
    // Centre of the parts' extent: x 0..50, y 0..37.2 (the text's line runs 7.2" below its top).
    close(b.at, { x: 25, y: 18.6 });
    expect(d.cadBlockDefs).toHaveLength(1);
    expect(d.cadBlockDefs![0].name).toBe('Block 1');
    let parts: { type: string }[] = [];
    store.commit((x) => (parts = explodeBlock(x, id!)));
    expect(parts.map((p) => p.type).sort()).toEqual(['cad', 'cad', 'text']);
    const line = store.data.cadShapes!.find((s) => s.kind === 'line' && s.color === '#ff0000')!;
    close(line.pts[0], { x: 0, y: 0 });
    close(line.pts[1], { x: 40, y: 0 });
    // The definition goes with its last instance.
    expect(store.data.cadBlocks).toHaveLength(0);
    expect(store.data.cadBlockDefs).toHaveLength(0);
    // One undo step back to the block, another to the loose parts.
    store.undo();
    expect(store.data.cadBlocks).toHaveLength(1);
    store.undo();
    expect(store.data.cadShapes).toHaveLength(3);
  });

  it('places the parts turned and scaled about the insertion point', () => {
    const b: CadBlock = { id: 'b', levelId: 'L1', def: 'd', at: { x: 100, y: 100 }, angle: Math.PI / 2, sx: 2, sy: 2 };
    // A quarter turn clockwise on screen maps +x to +y.
    close(blockPoint(b, { x: 10, y: 0 }), { x: 100, y: 120 });
    const circle: CadShape = { id: 'c', levelId: '', kind: 'circle', pts: [{ x: 0, y: 0 }], r: 5 };
    expect(placeShape(circle, b).r).toBeCloseTo(10);
    // Scaled out of proportion, a circle becomes an ellipse.
    const e = placeShape(circle, { ...b, angle: 0, sx: 2, sy: 1 });
    expect(e.kind).toBe('ellipse');
    expect([e.rx, e.ry]).toEqual([10, 5]);
  });

  it('moves, rotates, mirrors and copies as one object', () => {
    const store = plan();
    let id: string | null = null;
    store.commit((d) => (id = makeBlock(d, ['l', 'c'], [], 'L1')));
    const t = entityTypes.get('cad-block')!;
    store.commit((d) => t.translate!(d, id!, { x: 10, y: 0 }, []));
    close(findBlock(store.data, id!)!.at, { x: 35, y: 15 });
    store.commit((d) => t.rotate!(d, id!, Math.PI, { x: 0, y: 0 }));
    const b = findBlock(store.data, id!)!;
    close(b.at, { x: -35, y: -15 });
    expect(b.angle).toBeCloseTo(Math.PI);
    store.commit((d) => t.reflect!(d, id!, { x: 0, y: -100 }, { x: 0, y: 100 }));
    expect(findBlock(store.data, id!)!.sy).toBe(-1);
    const app = { store } as never;
    const clip = t.copy!(app, id!);
    let pasted: string | null = null;
    store.commit((d) => (pasted = t.paste!(d, clip, 'L1', { x: 0, y: 50 })));
    expect(store.data.cadBlocks).toHaveLength(2);
    // Copies share the definition.
    expect(findBlock(store.data, pasted!)!.def).toBe(findBlock(store.data, id!)!.def);
    expect(store.data.cadBlockDefs).toHaveLength(1);
  });
});
