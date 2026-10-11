import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { cadToWalls, mergeCollinear, type Seg } from './cad-to-walls';
import { writeCollada, writeObj } from './mesh-writers';
import { chainLines, type CadShape } from './cad-model';
import { arcExtremes } from './dxf-parser';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });
const rect = (x0: number, y0: number, x1: number, y1: number): Seg[] => [
  { a: P(x0, y0), b: P(x1, y0) },
  { a: P(x1, y0), b: P(x1, y1) },
  { a: P(x1, y1), b: P(x0, y1) },
  { a: P(x0, y1), b: P(x0, y0) },
];
const key = (w: { a: { x: number; y: number }; b: { x: number; y: number } }): string => {
  const [p, q] = [w.a, w.b].sort((m, n) => m.x - n.x || m.y - n.y);
  return `${p.x},${p.y}-${q.x},${q.y}`;
};

describe('CAD to walls', () => {
  it('pairs a rectangle drawn as double lines into four centre-line walls', () => {
    const segs = [...rect(0, 0, 240, 180), ...rect(6, 6, 234, 174)];
    const walls = cadToWalls(segs, { mode: 'pairs' });
    expect(walls).toHaveLength(4);
    expect(walls.every((w) => w.thickness === 6)).toBe(true);
    expect(walls.map(key).sort()).toEqual(['3,177-237,177', '237,3-237,177', '3,3-237,3', '3,3-3,177'].sort());
  });

  it('joins an interior wall to the exterior walls at T-junctions', () => {
    // The inner faces are broken where the interior wall meets them.
    const segs: Seg[] = [
      ...rect(0, 0, 240, 180),
      { a: P(6, 6), b: P(117.75, 6) },
      { a: P(122.25, 6), b: P(234, 6) },
      { a: P(234, 6), b: P(234, 174) },
      { a: P(234, 174), b: P(122.25, 174) },
      { a: P(117.75, 174), b: P(6, 174) },
      { a: P(6, 174), b: P(6, 6) },
      // Interior wall faces, 4.5" apart.
      { a: P(117.75, 6), b: P(117.75, 174) },
      { a: P(122.25, 6), b: P(122.25, 174) },
    ];
    const walls = cadToWalls(segs, { mode: 'pairs' });
    const interior = walls.find((w) => w.thickness === 4.5);
    expect(interior).toBeTruthy();
    // It runs from centre line to centre line of the exterior walls.
    expect(key(interior!)).toBe('120,3-120,177');
    // The exterior walls are continuous across the junction.
    expect(walls.filter((w) => w.thickness === 6)).toHaveLength(4);
  });

  it('treats single lines as centre lines and joins endpoints within 1"', () => {
    const segs: Seg[] = [
      { a: P(0, 0), b: P(100, 0) },
      { a: P(100.6, 0.4), b: P(100, 80) },
      { a: P(100, 80), b: P(0, 80) },
    ];
    const walls = cadToWalls(segs, { mode: 'centerlines', thickness: 4.5 });
    expect(walls).toHaveLength(3);
    expect(walls.every((w) => w.thickness === 4.5)).toBe(true);
    const ends = walls.flatMap((w) => [w.a, w.b]);
    // The near-miss corner was joined into one point.
    const corner = ends.filter((p) => Math.abs(p.x - 100.3) < 0.5 && Math.abs(p.y) < 0.5);
    expect(corner).toHaveLength(2);
    expect(corner[0]).toEqual(corner[1]);
  });

  it('bridges door gaps when asked', () => {
    const segs: Seg[] = [
      { a: P(0, 0), b: P(100, 0) },
      { a: P(136, 0), b: P(240, 0) },
      { a: P(0, 6), b: P(100, 6) },
      { a: P(136, 6), b: P(240, 6) },
    ];
    expect(cadToWalls(segs, { mode: 'pairs' })).toHaveLength(2);
    const bridged = cadToWalls(segs, { mode: 'pairs', bridgeGaps: 48 });
    expect(bridged).toHaveLength(1);
    expect(key(bridged[0])).toBe('0,3-240,3');
  });

  it('merges collinear pieces of a face line', () => {
    const merged = mergeCollinear(
      [
        { a: P(0, 0), b: P(50, 0) },
        { a: P(50.5, 0), b: P(100, 0) },
        { a: P(100, 0), b: P(60, 0) },
      ],
      1,
    );
    expect(merged).toHaveLength(1);
    expect(Math.min(merged[0].a.x, merged[0].b.x)).toBeCloseTo(0, 6);
    expect(Math.max(merged[0].a.x, merged[0].b.x)).toBeCloseTo(100, 6);
  });
});

describe('stored linework', () => {
  it('joins LINEs that meet end to end into polylines (same layer and style only)', () => {
    const line = (p: number[], extra: Partial<CadShape> = {}): CadShape => ({ l: 0, t: 'pl', p, ...extra }) as CadShape;
    const shapes: CadShape[] = [
      line([0, 0, 10, 0]),
      line([10, 10, 10, 0]), // reversed
      line([10, 10, 0, 10]),
      line([0, 10, 0, 0]),
      line([20, 0, 30, 0]),
      line([30, 0, 40, 0], { c: '#ff0000' }), // another colour: not joined
      { l: 0, t: 'ci', x: 5, y: 5, r: 1 },
    ];
    const out = chainLines(shapes);
    expect(out[0].t).toBe('ci');
    const polys = out.filter((s): s is Extract<CadShape, { t: 'pl' }> => s.t === 'pl');
    expect(polys).toHaveLength(3);
    const square = polys.find((s) => s.closed);
    expect(square?.p).toHaveLength(8);
    expect(polys.filter((s) => !s.closed).map((s) => s.p.length)).toEqual([4, 4]);
  });

  it('measures arcs by their real extent', () => {
    const pts = arcExtremes({ x: 0, y: 0 }, 10, 350, 100);
    const xs = pts.map((p) => p.x);
    const ys = pts.map((p) => p.y);
    expect(Math.max(...xs)).toBeCloseTo(10, 6); // passes 0°
    expect(Math.max(...ys)).toBeCloseTo(10, 6); // passes 90°
    expect(Math.min(...xs)).toBeCloseTo(-1.736, 3); // ends at 100°
  });
});

/** Checks that a string is well-formed XML (balanced tags, quoted attributes, valid entities). */
function wellFormed(text: string): { ok: boolean; error?: string; root?: string; counts: Record<string, number> } {
  const counts: Record<string, number> = {};
  const stack: string[] = [];
  let root: string | undefined;
  let i = 0;
  const body = text.replace(/^<\?xml[^?]*\?>\s*/, '');
  const tag = /<(\/?)([A-Za-z_][\w.:-]*)((?:\s+[A-Za-z_][\w.:-]*\s*=\s*(?:"[^"<]*"|'[^'<]*'))*)\s*(\/?)>/y;
  while (i < body.length) {
    const lt = body.indexOf('<', i);
    const textPart = body.slice(i, lt < 0 ? body.length : lt);
    if (/&(?!(amp|lt|gt|quot|apos|#\d+|#x[0-9a-fA-F]+);)/.test(textPart)) return { ok: false, error: `bad entity near ${i}`, counts };
    if (lt < 0) break;
    tag.lastIndex = lt;
    const m = tag.exec(body);
    if (!m) return { ok: false, error: `bad tag at ${lt}: ${body.slice(lt, lt + 40)}`, counts };
    const [, close, name, , selfClose] = m;
    if (close) {
      if (stack.pop() !== name) return { ok: false, error: `mismatched </${name}>`, counts };
    } else {
      counts[name] = (counts[name] ?? 0) + 1;
      if (!stack.length) {
        if (root) return { ok: false, error: 'two roots', counts };
        root = name;
      }
      if (!selfClose) stack.push(name);
    }
    i = tag.lastIndex;
  }
  return { ok: stack.length === 0 && !!root, error: stack.length ? `unclosed ${stack.join(',')}` : undefined, root, counts };
}

describe('COLLADA export', () => {
  const meshes = (): THREE.Mesh[] => {
    const white = new THREE.MeshStandardMaterial({ color: '#ffffff', name: 'paint-white' });
    const glass = new THREE.MeshStandardMaterial({ color: '#a0c8e0', name: 'glass "clear" & <tinted>', transparent: true, opacity: 0.3 });
    const box = new THREE.Mesh(new THREE.BoxGeometry(10, 20, 30), white);
    box.name = 'wall-wall-w1';
    // Two material groups on one non-indexed mesh.
    const g = new THREE.BoxGeometry(5, 5, 5).toNonIndexed();
    g.clearGroups();
    g.addGroup(0, 18, 0);
    g.addGroup(18, 18, 1);
    const multi = new THREE.Mesh(g, [white, glass]);
    multi.name = 'window <o7>';
    return [box, multi];
  };

  it('writes well-formed COLLADA 1.4.1 with units, geometry and materials', () => {
    const text = writeCollada(meshes(), { date: '2026-01-01T00:00:00Z' });
    const r = wellFormed(text);
    expect(r.error).toBeUndefined();
    expect(r.ok).toBe(true);
    expect(r.root).toBe('COLLADA');
    expect(text).toContain('<unit name="inch" meter="0.0254"/>');
    expect(text).toContain('<up_axis>Y_UP</up_axis>');
    expect(r.counts.geometry).toBe(2);
    expect(r.counts.node).toBe(2);
    expect(r.counts.material).toBe(2);
    expect(r.counts.triangles).toBe(3);
    // 12 triangles in the box: 36 index pairs.
    const p = /<triangles material="paint-white" count="12">.*?<p>([^<]*)<\/p>/.exec(text);
    expect(p?.[1].trim().split(/\s+/)).toHaveLength(72);
    expect(text).toContain('<transparency><float sid="transparency">0.3</float></transparency>');
  });

  it('writes OBJ with an MTL library', () => {
    const { obj, mtl } = writeObj(meshes(), 'house.mtl');
    expect(obj).toContain('mtllib house.mtl');
    expect(obj.split('\n').filter((l) => l.startsWith('f ')).length).toBe(12 + 12);
    expect(obj.split('\n').filter((l) => l.startsWith('v ')).length).toBe(24 + 36);
    expect(mtl).toContain('newmtl paint-white');
    expect(mtl).toMatch(/Kd 1 1 1/);
    // Face indices stay within the vertex count.
    const maxIndex = Math.max(...obj.split('\n').filter((l) => l.startsWith('f ')).flatMap((l) => l.slice(2).split(' ').map((v) => Number(v.split('//')[0]))));
    expect(maxIndex).toBe(60);
  });
});
