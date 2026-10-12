import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, PlanStore } from '../../core/model';
import { annoSnap } from '../annotations/snapping';
import { breakShape, cornerLines, extendShape, trimShape } from './edit';
import { arcThrough, chamferLines, filletLines, joinChains, offsetPolyline, dropCollinear, shapePieces, intersectPieces } from './geom';
import { arcFromAngles } from './tools';
import { arcAbout, freeFormArc, tangentArc } from './arcs';
import { stretchMovers } from './stretch';
import type { CadShape } from './types';

const line = (id: string, a: Vec2, b: Vec2, extra: Partial<CadShape> = {}): CadShape => ({ id, levelId: 'L1', kind: 'line', pts: [a, b], ...extra });
const close = (p: Vec2, q: Vec2): void => {
  expect(p.x).toBeCloseTo(q.x, 2);
  expect(p.y).toBeCloseTo(q.y, 2);
};

describe('CAD edit tools', () => {
  it('Add Break splits a line, a polyline and an arc where clicked', () => {
    const l = breakShape(line('l', { x: 0, y: 0 }, { x: 100, y: 0 }, { arrowEnd: 'arrow' }), { x: 40, y: 2 })!;
    expect(l).toHaveLength(2);
    close(l[0].pts[1], { x: 40, y: 0 });
    close(l[1].pts[0], { x: 40, y: 0 });
    // The arrow stays on the end it was on.
    expect(l[0].arrowEnd).toBeUndefined();
    expect(l[1].arrowEnd).toBe('arrow');
    expect(breakShape(line('l', { x: 0, y: 0 }, { x: 100, y: 0 }), { x: 0.2, y: 0 })).toBeNull();

    const poly: CadShape = { id: 'p', levelId: 'L1', kind: 'polyline', pts: [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }] };
    const pp = breakShape(poly, { x: 100, y: 50 })!;
    expect(pp.map((s) => s.pts.length)).toEqual([3, 2]);
    expect(pp[1].kind).toBe('line');

    const arc: CadShape = { id: 'a', levelId: 'L1', kind: 'arc', pts: [{ x: -50, y: 0 }, { x: 0, y: -50 }, { x: 50, y: 0 }] };
    const aa = breakShape(arc, { x: 0, y: -50 })!;
    expect(aa).toHaveLength(2);
    // Both halves stay on the same circle.
    for (const s of aa) {
      const c = arcThrough(s.pts[0], s.pts[1], s.pts[2])!;
      close(c.c, { x: 0, y: 0 });
      expect(c.r).toBeCloseTo(50, 2);
    }
  });

  it('Join, Fillet and Chamfer make two lines meet at their corner', () => {
    const a = line('a', { x: 0, y: 0 }, { x: 80, y: 0 });
    const b = line('b', { x: 100, y: 20 }, { x: 100, y: 120 });
    const joined = cornerLines(a, { x: 10, y: 0 }, b, { x: 100, y: 100 }, 'join', 12, 6)!;
    // Same style: one polyline through the corner.
    expect(joined).toHaveLength(1);
    expect(joined[0].kind).toBe('polyline');
    close(joined[0].pts[1], { x: 100, y: 0 });

    const f = cornerLines(a, { x: 10, y: 0 }, b, { x: 100, y: 100 }, 'fillet', 12, 6)!;
    expect(f.map((s) => s.kind)).toEqual(['line', 'arc', 'line']);
    close(f[0].pts[1], { x: 88, y: 0 });
    close(f[2].pts[1], { x: 100, y: 12 });
    const arc = arcThrough(f[1].pts[0], f[1].pts[1], f[1].pts[2])!;
    expect(arc.r).toBeCloseTo(12, 2);
    close(arc.c, { x: 88, y: 12 });

    const c = chamferLines({ a: a.pts[0], b: a.pts[1] }, { x: 10, y: 0 }, { a: b.pts[0], b: b.pts[1] }, { x: 100, y: 100 }, 6, 6)!;
    close(c.cut![0], { x: 94, y: 0 });
    close(c.cut![1], { x: 100, y: 6 });
    // Parallel lines never meet.
    expect(filletLines({ a: { x: 0, y: 0 }, b: { x: 10, y: 0 } }, { x: 1, y: 0 }, { a: { x: 0, y: 5 }, b: { x: 10, y: 5 } }, { x: 1, y: 5 }, 2)).toBeNull();
  });

  it('Trim removes the clicked part between boundaries; Extend reaches the boundary', () => {
    const boundary = [...shapePieces(line('v1', { x: 30, y: -50 }, { x: 30, y: 50 })), ...shapePieces(line('v2', { x: 70, y: -50 }, { x: 70, y: 50 }))];
    const target = line('t', { x: 0, y: 0 }, { x: 100, y: 0 }, { arrowStart: 'dot', arrowEnd: 'arrow' });
    const mid = trimShape(target, { x: 50, y: 0 }, boundary)!;
    expect(mid.map((s) => [s.pts[0].x, s.pts[1].x])).toEqual([
      [0, 30],
      [70, 100],
    ]);
    expect(mid[0].arrowStart).toBe('dot');
    expect(mid[1].arrowEnd).toBe('arrow');
    const end = trimShape(target, { x: 90, y: 0 }, boundary)!;
    expect(end.map((s) => [s.pts[0].x, s.pts[1].x])).toEqual([[0, 70]]);
    expect(trimShape(line('x', { x: 0, y: 10 }, { x: 20, y: 10 }), { x: 5, y: 10 }, boundary)).toBeNull();

    const short = line('s', { x: 0, y: 20 }, { x: 50, y: 20 });
    const ext = extendShape(short, { x: 48, y: 20 }, boundary)!;
    close(ext.pts[1], { x: 70, y: 20 });
    close(ext.pts[0], { x: 0, y: 20 });
    expect(extendShape(line('n', { x: 0, y: 80 }, { x: 10, y: 80 }), { x: 9, y: 80 }, boundary)).toBeNull();
  });

  it('offsets, joins and simplifies polylines', () => {
    const sq = [
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 100 },
      { x: 0, y: 100 },
    ];
    // Left of each edge (x/y algebra) of this outline is its inside.
    const inner = offsetPolyline(sq, 10, true);
    expect(inner).toEqual([
      { x: 10, y: 10 },
      { x: 90, y: 10 },
      { x: 90, y: 90 },
      { x: 10, y: 90 },
    ]);
    const open = offsetPolyline([{ x: 0, y: 0 }, { x: 100, y: 0 }], -5, false);
    expect(open).toEqual([
      { x: 0, y: -5 },
      { x: 100, y: -5 },
    ]);
    expect(joinChains([{ x: 0, y: 0 }, { x: 10, y: 0 }], [{ x: 20, y: 5 }, { x: 10, y: 0.2 }])).toEqual([
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 20, y: 5 },
    ]);
    expect(joinChains([{ x: 0, y: 0 }, { x: 10, y: 0 }], [{ x: 30, y: 0 }, { x: 40, y: 0 }])).toBeNull();
    expect(dropCollinear([{ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }])).toEqual([
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
    ]);
  });

  it('a Free Form Arc follows the drag; a straight drag makes none', () => {
    const path = [0, 1, 2, 3, 4, 5, 6].map((k) => ({ x: 50 * Math.cos(Math.PI - (k * Math.PI) / 6), y: -50 * Math.sin(Math.PI - (k * Math.PI) / 6) }));
    const arc = freeFormArc({ x: -50, y: 0 }, path, { x: 50, y: 0 })!;
    const a = arcThrough(arc[0], arc[1], arc[2])!;
    close(a.c, { x: 0, y: 0 });
    expect(a.r).toBeCloseTo(50, 1);
    expect(freeFormArc({ x: 0, y: 0 }, [{ x: 50, y: 0.1 }], { x: 100, y: 0 })).toBeNull();
  });

  it('Arc Creation Modes: about a centre with a sweep, and from a start along a tangent', () => {
    // A quarter turn clockwise on screen from east is south (plan y runs down).
    const q = arcAbout({ x: 0, y: 0 }, { x: 10, y: 0 }, Math.PI / 2)!;
    close(q[2], { x: 0, y: 10 });
    close(q[1], { x: 7.071, y: 7.071 });
    // Three-quarters the other way ends at south too, passing north-west.
    const big = arcAbout({ x: 0, y: 0 }, { x: 10, y: 0 }, (-3 * Math.PI) / 2)!;
    close(big[2], { x: 0, y: 10 });
    close(big[1], { x: -7.071, y: -7.071 });
    expect(arcAbout({ x: 0, y: 0 }, { x: 10, y: 0 }, 0.001)).toBeNull();
    // Leaving the origin eastward and ending at (10, 10): a quarter circle about (0, 10).
    const t = tangentArc({ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 10, y: 10 })!;
    const c = arcThrough(t[0], t[1], t[2])!;
    close(c.c, { x: 0, y: 10 });
    expect(c.r).toBeCloseTo(10, 3);
    close(t[1], { x: 7.071, y: 10 - 7.071 });
    // Leaving westward to the same end: the long way round, through the far side.
    const w = tangentArc({ x: 0, y: 0 }, { x: -5, y: 0 }, { x: 10, y: 10 })!;
    expect(w[1].x).toBeLessThan(0);
    expect(tangentArc({ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 20, y: 0 })).toBeNull();
  });

  it('Input Arc: angles run counter-clockwise from east, as in Chief', () => {
    const [s, m, e] = arcFromAngles({ x: 0, y: 0 }, 10, 0, 90)!;
    close(s, { x: 10, y: 0 });
    // 45° counter-clockwise is up and to the right on screen (plan y runs down).
    close(m, { x: 7.071, y: -7.071 });
    close(e, { x: 0, y: -10 });
    // From 270° to 90° the arc passes through east (0°).
    const [, m2] = arcFromAngles({ x: 0, y: 0 }, 10, 270, 90)!;
    close(m2, { x: 10, y: 0 });
    expect(arcFromAngles({ x: 0, y: 0 }, 10, 30, 30)).toBeNull();
  });

  it('intersects lines with circles and arcs only within their sweep', () => {
    const circle = shapePieces({ id: 'c', levelId: 'L1', kind: 'circle', pts: [{ x: 0, y: 0 }], r: 10 })[0];
    const across = shapePieces(line('l', { x: -20, y: 0 }, { x: 20, y: 0 }))[0];
    expect(intersectPieces(across, circle).map((p) => Math.round(p.x)).sort((a, b) => a - b)).toEqual([-10, 10]);
    const upper = shapePieces({ id: 'a', levelId: 'L1', kind: 'arc', pts: [{ x: -10, y: 0 }, { x: 0, y: -10 }, { x: 10, y: 0 }] })[0];
    const low = shapePieces(line('m', { x: -20, y: 5 }, { x: 20, y: 5 }))[0];
    expect(intersectPieces(low, upper)).toHaveLength(0);
  });
});

describe('Stretch CAD', () => {
  it('moves the points inside the rectangle: lines crossing it stretch, shapes inside move, text moves whole', () => {
    const d = emptyPlan();
    d.cadShapes = [
      line('l', { x: 0, y: 0 }, { x: 100, y: 0 }),
      { id: 'r', levelId: 'L1', kind: 'polyline', closed: true, rect: true, pts: [{ x: 0, y: 20 }, { x: 100, y: 20 }, { x: 100, y: 60 }, { x: 0, y: 60 }] },
      { id: 'c', levelId: 'L1', kind: 'circle', pts: [{ x: 95, y: 90 }], r: 10 },
      { id: 'o', levelId: 'L2', kind: 'line', pts: [{ x: 0, y: 0 }, { x: 100, y: 0 }] },
    ];
    d.annotations = [{ kind: 'text', id: 't', levelId: 'L1', at: { x: 98, y: 100 }, text: 'A', size: 6, leaders: [{ pts: [{ x: 50, y: 120 }], head: 'arrow' }] }];
    const movers = stretchMovers(d, 'L1', { a: { x: 80, y: -10 }, b: { x: 120, y: 110 } });
    for (const m of movers) m(d, { x: 24, y: 0 });
    const [l, r, c, o] = d.cadShapes;
    expect(l.pts).toEqual([{ x: 0, y: 0 }, { x: 124, y: 0 }]);
    expect(r.pts.map((p) => p.x)).toEqual([0, 124, 124, 0]);
    // Still a rectangle after a straight stretch.
    expect(r.rect).toBe(true);
    expect(c.pts[0]).toEqual({ x: 119, y: 90 });
    expect(o.pts[1]).toEqual({ x: 100, y: 0 });
    const t = d.annotations[0] as { at: Vec2; leaders: { pts: Vec2[] }[] };
    expect(t.at).toEqual({ x: 122, y: 100 });
    expect(t.leaders[0].pts[0]).toEqual({ x: 74, y: 120 });
  });
});

describe('object snaps for CAD and dimension tools', () => {
  const app = (() => {
    const store = new PlanStore();
    const d = emptyPlan();
    d.cadShapes = [line('h', { x: 0, y: 0 }, { x: 100, y: 0 }), line('v', { x: 40, y: -50 }, { x: 40, y: 50 }), { id: 'c', levelId: 'L1', kind: 'circle', pts: [{ x: 200, y: 0 }], r: 20 }];
    store.load(d);
    const editor = { zoom: 1, snap: (p: Vec2) => ({ point: p, kind: 'grid' }) };
    return { store, levelId: 'L1', editor, prefs: { get: () => undefined } } as unknown as App;
  })();
  const at = (p: Vec2, opts?: Parameters<typeof annoSnap>[2]): string => {
    const s = annoSnap(app, p, opts);
    return `${s.kind} ${Math.round(s.point.x)},${Math.round(s.point.y)}`;
  };

  it('snaps to ends, midpoints, intersections, centres and quadrants', () => {
    expect(at({ x: 2, y: 3 })).toBe('cad 0,0');
    expect(at({ x: 52, y: 4 })).toBe('mid 50,0');
    expect(at({ x: 37, y: 2 })).toBe('intersection 40,0');
    expect(at({ x: 203, y: -2 })).toBe('center 200,0');
    expect(at({ x: 219, y: 3 })).toBe('quadrant 220,0');
  });

  it('snaps perpendicular from the last point, and onto a line', () => {
    expect(at({ x: 78, y: 3 }, { from: { x: 75, y: 60 }, free: true })).toBe('perp 75,0');
    expect(at({ x: 75, y: 4 }, { free: true })).toBe('nearest 75,0');
  });
});
