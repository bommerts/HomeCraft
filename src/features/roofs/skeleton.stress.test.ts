import { describe, expect, it } from 'vitest';
import { dot, labelPoint, norm, perp, pointInPolygon, polygonArea, sub, type Vec2 } from '../../core/geometry';
import { ccw, unionByEdges } from './poly';
import { straightSkeleton, type SkEdge } from './skeleton';

function runLoops(loops: Vec2[][], speed = 2) {
  const edges: SkEdge[] = [];
  const lv = loops.map((poly) =>
    poly.map((a, i) => {
      const b = poly[(i + 1) % poly.length];
      const n = perp(norm(sub(b, a)));
      edges.push({ n, c: dot(a, n), s: speed });
      return { edge: edges.length - 1, p: a };
    }),
  );
  return straightSkeleton(edges, lv, 0);
}
const totalArea = (r: ReturnType<typeof runLoops>): number => r.faces.reduce((s, f) => s + f.loops.reduce((a, l) => a + polygonArea(l), 0), 0);

/** Problems: vertices whose heights differ between the faces sharing them, faces overlapping at sample points. */
function consistency(r: ReturnType<typeof runLoops>, region: Vec2[][]): string[] {
  const out: string[] = [];
  const verts: { p: Vec2; h: number }[] = [];
  for (const f of r.faces) {
    for (const l of f.loops) {
      for (const q of l) {
        const h = (dot(q, f.n) - f.c) / f.s;
        if (h < -1e-3) out.push(`negative height ${h.toFixed(4)}`);
        verts.push({ p: q, h });
      }
    }
  }
  for (let i = 0; i < verts.length; i++) {
    for (let j = i + 1; j < verts.length; j++) {
      const a = verts[i];
      const b = verts[j];
      if (Math.abs(a.p.x - b.p.x) < 1e-3 && Math.abs(a.p.y - b.p.y) < 1e-3 && Math.abs(a.h - b.h) > 1e-3) out.push(`height mismatch at ${a.p.x.toFixed(2)},${a.p.y.toFixed(2)}: ${a.h.toFixed(4)} vs ${b.h.toFixed(4)}`);
    }
  }
  // Sample points: each interior point lies in exactly one face.
  const xs = region[0].map((p) => p.x);
  const ys = region[0].map((p) => p.y);
  for (let x = Math.min(...xs) + 3.17; x < Math.max(...xs); x += 17.3) {
    for (let y = Math.min(...ys) + 2.71; y < Math.max(...ys); y += 13.9) {
      const p = { x, y };
      const inRegion = pointInPolygon(p, region[0]) && !region.slice(1).some((h) => pointInPolygon(p, h));
      if (!inRegion) continue;
      const n = r.faces.reduce((s, f) => s + f.loops.filter((l) => pointInPolygon(p, l)).length, 0);
      if (n !== 1) out.push(`point ${x.toFixed(1)},${y.toFixed(1)} in ${n} faces`);
    }
  }
  return out.slice(0, 5);
}
const P = (pts: number[][]): Vec2[] => pts.map(([x, y]) => ({ x: x * 12, y: y * 12 }));

const shapes: Record<string, Vec2[]> = {
  U: P([[0, 0], [40, 0], [40, 30], [28, 30], [28, 12], [12, 12], [12, 30], [0, 30]]),
  H: P([[0, 0], [12, 0], [12, 10], [28, 10], [28, 0], [40, 0], [40, 36], [28, 36], [28, 26], [12, 26], [12, 36], [0, 36]]),
  plus: P([[12, 0], [24, 0], [24, 12], [36, 12], [36, 24], [24, 24], [24, 36], [12, 36], [12, 24], [0, 24], [0, 12], [12, 12]]),
  octagon: P([[10, 0], [30, 0], [40, 10], [40, 30], [30, 40], [10, 40], [0, 30], [0, 10]]),
  bay: P([[0, 0], [40, 0], [40, 30], [26, 30], [24, 33], [16, 33], [14, 30], [0, 30]]),
  bumpout: P([[0, 0], [44, 0], [44, 32], [30, 32], [30, 36], [18, 36], [18, 32], [0, 32]]),
  stepped: P([[0, 0], [20, 0], [20, 6], [34, 6], [34, 20], [44, 20], [44, 40], [0, 40]]),
  angled: P([[0, 0], [36, 0], [44, 8], [44, 30], [0, 30]]),
};

/** Union of axis-aligned rectangles on a 6' raster (shared cell edges cancel). */
function unionRects(rects: number[][]): { outer: Vec2[]; holes: Vec2[][] }[] {
  const cells = new Set<string>();
  for (const [x0, y0, w, h] of rects) for (let x = x0; x < x0 + w; x += 6) for (let y = y0; y < y0 + h; y += 6) cells.add(`${x},${y}`);
  const squares = [...cells].map((c) => {
    const [x, y] = c.split(',').map(Number);
    return ccw(P([[x, y], [x + 6, y], [x + 6, y + 6], [x, y + 6]]));
  });
  const loops = unionByEdges(squares);
  const outers = loops.filter((l) => polygonArea(l) > 0).map((outer) => ({ outer, holes: [] as Vec2[][] }));
  for (const h of loops.filter((l) => polygonArea(l) < 0)) {
    const p = labelPoint([...h].reverse());
    outers.find((o) => pointInPolygon(p, o.outer))?.holes.push(h);
  }
  return outers;
}

describe('straight skeleton (stress)', () => {
  for (const [name, poly] of Object.entries(shapes)) {
    it(`covers the ${name} footprint exactly`, () => {
      const r = runLoops([poly]);
      expect(r.ok).toBe(true);
      expect(totalArea(r)).toBeCloseTo(Math.abs(polygonArea(poly)), 1);
      for (const f of r.faces) for (const l of f.loops) expect(polygonArea(l)).toBeGreaterThan(0);
      expect(consistency(r, [poly])).toEqual([]);
    });
  }

  it('roofs around a courtyard (polygon with a hole)', () => {
    const outer = P([[0, 0], [60, 0], [60, 50], [0, 50]]);
    const hole = P([[20, 15], [20, 35], [40, 35], [40, 15]]); // clockwise
    const r = runLoops([outer, hole]);
    expect(r.ok).toBe(true);
    expect(totalArea(r)).toBeCloseTo(Math.abs(polygonArea(outer)) - Math.abs(polygonArea(hole)), 1);
    expect(consistency(r, [outer, hole])).toEqual([]);
  });

  it('survives random rectilinear unions', () => {
    let seed = 7;
    const rnd = (): number => {
      seed = (seed * 16807) % 2147483647;
      return seed / 2147483647;
    };
    let tested = 0;
    const failures: string[] = [];
    for (let k = 0; k < 150; k++) {
      const rects: number[][] = [];
      const n = 2 + Math.floor(rnd() * 3);
      for (let i = 0; i < n; i++) rects.push([Math.floor(rnd() * 6) * 6, Math.floor(rnd() * 6) * 6, 12 + Math.floor(rnd() * 4) * 6, 12 + Math.floor(rnd() * 4) * 6]);
      for (const reg of unionRects(rects)) {
        const r = runLoops([reg.outer, ...reg.holes]);
        const want = Math.abs(polygonArea(reg.outer)) - reg.holes.reduce((s, h) => s + Math.abs(polygonArea(h)), 0);
        const err = Math.abs(totalArea(r) - want) / want;
        const issues = consistency(r, [reg.outer, ...reg.holes]);
        if (!r.ok || err > 1e-3 || issues.length) failures.push(`case ${k}: ok=${r.ok} err=${err.toFixed(4)} ${issues.join('; ')} rects=${JSON.stringify(rects)}`);
        tested++;
      }
    }
    expect(failures).toEqual([]);
    expect(tested).toBeGreaterThan(50);
  });
});
