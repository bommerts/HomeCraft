// IFC GlobalIds, STEP reading/writing, and export -> import round trips.

import { describe, expect, it } from 'vitest';
import { addLevel, addWall, emptyPlan, PlanStore, samplePlan, type PlanData, type Wall } from '../../core/model';
import { dist, type Vec2 } from '../../core/geometry';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import { compressGuid, expandGuid, GuidSource, isIfcGuid, nameUuid } from './guid';
import { DERIVED, encodeString, formatReal, parseStep, StepWriter, enm, int, typed } from './step';
import { cleanPolygon, compoundAngle, exportIfc } from './export';
import { healJoints, importIfc, longDirection } from './import';
import { builtinTemplate } from '../templates/builtins';

// ---------------------------------------------------------------------------

describe('IFC GlobalId', () => {
  it('compresses known UUIDs', () => {
    expect(compressGuid('00000000-0000-0000-0000-000000000000')).toBe('0000000000000000000000');
    expect(compressGuid('ffffffff-ffff-ffff-ffff-ffffffffffff')).toBe('3$$$$$$$$$$$$$$$$$$$$$');
    expect(compressGuid('{00000000-0000-0000-0000-000000000040}')).toBe('0000000000000000000010');
  });

  it('round-trips random UUIDs and produces valid ids', () => {
    for (let i = 0; i < 200; i++) {
      const hex = Array.from({ length: 32 }, () => '0123456789abcdef'[Math.floor(Math.random() * 16)]).join('');
      const uuid = `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
      const g = compressGuid(uuid);
      expect(g).toHaveLength(22);
      expect(isIfcGuid(g)).toBe(true);
      expect(expandGuid(g)).toBe(uuid);
    }
  });

  it('rejects malformed input', () => {
    expect(() => compressGuid('not-a-uuid')).toThrow();
    expect(isIfcGuid('4000000000000000000000')).toBe(false); // first char must be 0-3
    expect(isIfcGuid('00000000000000000000!0')).toBe(false);
  });

  it('derives stable, unique ids', () => {
    expect(nameUuid('seed', 'wall:w1')).toBe(nameUuid('seed', 'wall:w1'));
    expect(nameUuid('seed', 'wall:w1')).not.toBe(nameUuid('seed', 'wall:w2'));
    expect(nameUuid('seed-a', 'wall:w1')).not.toBe(nameUuid('seed-b', 'wall:w1'));
    const src = new GuidSource('s');
    const stored = compressGuid(nameUuid('x', 'y'));
    expect(src.get('a', stored)).toBe(stored);
    // A second entity carrying the same stored id (a split wall) gets its own.
    const second = src.get('b', stored);
    expect(second).not.toBe(stored);
    expect(isIfcGuid(second)).toBe(true);
  });
});

// ---------------------------------------------------------------------------

describe('STEP values', () => {
  it('formats reals with a decimal point', () => {
    expect(formatReal(1)).toBe('1.');
    expect(formatReal(-0)).toBe('0.');
    expect(formatReal(0.25)).toBe('0.25');
    expect(formatReal(1e-5)).toBe('0.00001');
    expect(formatReal(1e-7)).toBe('1.E-7');
    expect(formatReal(-2.5e21)).toBe('-2.5E+21');
  });

  it('encodes strings with quotes, backslashes and unicode', () => {
    expect(encodeString("It's")).toBe("'It''s'");
    expect(encodeString('a\\b')).toBe("'a\\\\b'");
    expect(encodeString('Küche')).toBe("'K\\X2\\00FC\\X0\\che'");
    expect(encodeString('😀')).toBe("'\\X4\\0001F600\\X0\\'");
  });

  it('parses tricky values', () => {
    const text = `ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');
FILE_NAME('a.ifc','2024-01-01T00:00:00',(''),(''),'pre','Revit','');
FILE_SCHEMA(('IFC2X3'));
ENDSEC;
DATA;
/* a comment; with a semicolon */
#1= IFCLABEL_HOLDER('It''s a \\X2\\00E9\\X0\\t\\X2\\00E9\\X0\\', 'back\\\\slash', '\\X4\\0001F600\\X0\\', '\\S\\i', 'semi;colon');
#2=IFCTHING($,*,.T.,.ELEMENT.,-1.5E-3,42,1.,(1.,2.,(3.,4.)),IFCLABEL('x'),IFCLENGTHMEASURE(2.5),#1,());
#3 =
  IFCMULTI ( 'line' ,
    #2 , ( #1 , #2 ) ) ;
#4=(IFCA(1)IFCB('b'));
#5=IFCBIN("0FF");
ENDSEC;
END-ISO-10303-21;
`;
    const f = parseStep(text);
    expect(f.schema).toBe('IFC2X3');
    const e1 = f.entities.get(1)!;
    expect(e1.args).toEqual(["It's a été", 'back\\slash', '😀', 'é', 'semi;colon']);
    const e2 = f.entities.get(2)!;
    expect(e2.type).toBe('IFCTHING');
    expect(e2.args[0]).toBeNull();
    expect(e2.args[1]).toBe(DERIVED);
    expect(e2.args[2]).toEqual({ enum: 'T' });
    expect(e2.args[3]).toEqual({ enum: 'ELEMENT' });
    expect(e2.args[4]).toBeCloseTo(-0.0015, 10);
    expect(e2.args[5]).toBe(42);
    expect(e2.args[6]).toBe(1);
    expect(e2.args[7]).toEqual([1, 2, [3, 4]]);
    expect(e2.args[8]).toEqual({ type: 'IFCLABEL', value: 'x' });
    expect(e2.args[9]).toEqual({ type: 'IFCLENGTHMEASURE', value: 2.5 });
    expect(e2.args[10]).toEqual({ ref: 1 });
    expect(e2.args[11]).toEqual([]);
    expect(f.entities.get(3)!.args).toEqual(['line', { ref: 2 }, [{ ref: 1 }, { ref: 2 }]]);
    expect(f.entities.get(4)!.parts?.map((p) => p.type)).toEqual(['IFCA', 'IFCB']);
    expect(f.entities.get(5)!.args[0]).toEqual({ binary: '0FF' });
  });

  it('round-trips through the writer', () => {
    const w = new StepWriter();
    const a = w.add('IFCCARTESIANPOINT', [0.5, -1, 1e-7]);
    w.add('IFCTEST', a, "Ünïcödé 'q'", enm('AREA'), int(3), typed('IFCBOOLEAN', true), DERIVED, null, [a, a]);
    const text = w.toString({
      description: ['x'],
      name: 'n.ifc',
      timeStamp: '2024-01-01T00:00:00',
      author: [''],
      organization: [''],
      preprocessor: 'p',
      originatingSystem: 'o',
      authorization: '',
      schema: 'IFC4',
    });
    const f = parseStep(text);
    expect(f.schema).toBe('IFC4');
    expect(f.entities.get(1)!.args[0]).toEqual([0.5, -1, 1e-7]);
    expect(f.entities.get(2)!.args).toEqual([{ ref: 1 }, "Ünïcödé 'q'", { enum: 'AREA' }, 3, { type: 'IFCBOOLEAN', value: { enum: 'T' } }, DERIVED, null, [{ ref: 1 }, { ref: 1 }]]);
  });

  it('reports malformed files', () => {
    expect(() => parseStep('hello')).toThrow();
    expect(() => parseStep("ISO-10303-21;\nDATA;\n#1=IFCX('unterminated);\nENDSEC;")).toThrow(/line/);
  });
});

// ---------------------------------------------------------------------------
// Geometry helpers

describe('import geometry helpers', () => {
  it('finds the long direction of a rotated rectangle', () => {
    const c = Math.cos(0.3);
    const s = Math.sin(0.3);
    const pts: [number, number][] = [
      [0, 0],
      [100, 0],
      [100, 6],
      [0, 6],
    ].map(([x, y]) => [x * c - y * s, x * s + y * c]);
    const d = longDirection(pts)!;
    expect(Math.abs(d[0] * c + d[1] * s)).toBeCloseTo(1, 6);
  });

  it('heals butt joints and offset reference lines into centreline corners', () => {
    const walls = [
      { a: { x: 0, y: 0 }, b: { x: 200, y: 0 }, thickness: 8 },
      { a: { x: 200, y: 4 }, b: { x: 200, y: 150 }, thickness: 8 }, // stops at the inner face
      { a: { x: 204, y: 150 }, b: { x: -4, y: 150 }, thickness: 8 }, // overshoots both ways
      { a: { x: 0, y: 146 }, b: { x: 0, y: 4 }, thickness: 8 },
    ];
    healJoints(walls);
    const near = (p: Vec2, q: Vec2): boolean => dist(p, q) < 1e-6;
    expect(near(walls[1].a, { x: 200, y: 0 })).toBe(true);
    expect(near(walls[2].a, { x: 200, y: 150 })).toBe(true);
    expect(near(walls[2].b, { x: 0, y: 150 })).toBe(true);
    expect(near(walls[3].a, { x: 0, y: 150 })).toBe(true);
    expect(near(walls[3].b, { x: 0, y: 0 })).toBe(true);
  });

  it('writes latitude/longitude as degrees, minutes, seconds and millionths', () => {
    expect(compoundAngle(39.1)).toEqual([{ int: 39 }, { int: 6 }, { int: 0 }, { int: 0 }]);
    expect(compoundAngle(-94.6)).toEqual([{ int: -94 }, { int: -36 }, { int: 0 }, { int: 0 }]);
    for (const deg of [-94.6, 12.3456789, 0.0000001, 179.9999999, 51.5007292]) {
      const [d, m, s, u] = (compoundAngle(deg) as { int: number }[]).map((x) => Math.abs(x.int));
      expect(m).toBeLessThan(60);
      expect(s).toBeLessThan(60);
      expect(u).toBeLessThan(1e6);
      expect(d + m / 60 + s / 3600 + u / 3.6e9).toBeCloseTo(Math.abs(deg), 9);
    }
  });

  it('cleans export polygons', () => {
    const p = cleanPolygon([
      [0, 0],
      [0, 0],
      [1, 0],
      [2, 0],
      [2, 1],
      [0, 1],
    ])!;
    expect(p).toHaveLength(4);
    expect(cleanPolygon([[0, 0], [1, 0], [2, 0]])).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// Round trips

function load(data: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(data);
  return s;
}

/** Merged collinear wall runs per level as sorted "x1,y1-x2,y2" strings (rounded). */
function wallSegments(store: PlanStore, levelId: string): string[] {
  const r = (n: number): number => Math.round(n * 10) / 10 + 0;
  return store
    .wallsOn(levelId)
    .map((w) => {
      const [p, q] = [w.a, w.b].sort((m, n) => m.x - n.x || m.y - n.y);
      return `${r(p.x)},${r(p.y)}-${r(q.x)},${r(q.y)}`;
    })
    .sort();
}

const totalLength = (store: PlanStore, levelId: string): number => store.wallsOn(levelId).reduce((t, w) => t + dist(w.a, w.b), 0);

function openingWorld(store: PlanStore, id: string): { c: Vec2; o: ReturnType<PlanStore['opening']> } {
  const o = store.opening(id)!;
  const w = store.wall(o.wallId)!;
  const L = dist(w.a, w.b);
  const c = { x: w.a.x + ((w.b.x - w.a.x) * o.offset) / L, y: w.a.y + ((w.b.y - w.a.y) * o.offset) / L };
  return { c, o };
}

/** The door's hinge point and swing side as world-space facts (independent of wall direction). */
function doorFacts(store: PlanStore, id: string): { hinge: Vec2; swing: Vec2 } {
  const o = store.opening(id)!;
  const w = store.wall(o.wallId)!;
  const L = dist(w.a, w.b);
  const u = { x: (w.b.x - w.a.x) / L, y: (w.b.y - w.a.y) / L };
  const n = { x: -u.y, y: u.x };
  const s = o.hingeAtB ? o.offset + o.width / 2 : o.offset - o.width / 2;
  const sign = o.swingRight ? -1 : 1;
  return { hinge: { x: Math.round(w.a.x + u.x * s), y: Math.round(w.a.y + u.y * s) }, swing: { x: Math.round(n.x * sign), y: Math.round(n.y * sign) } };
}

describe('IFC export -> import round trip', () => {
  it('keeps the sample house walls, lengths, doors, windows and rooms', () => {
    const src = load(samplePlan());
    const L = src.data.levels[0].id;
    const { text, counts } = exportIfc(src, { projectName: 'Sample', timeStamp: new Date(0) });
    expect(text.startsWith('ISO-10303-21;')).toBe(true);
    expect(text).toContain("FILE_SCHEMA(('IFC4'));");
    expect(counts.walls).toBe(src.data.walls.length);
    expect(counts.doors + counts.windows).toBe(src.data.openings.length);
    expect(counts.spaces).toBe(src.rooms(L).length);

    const { plan, summary } = importIfc(text);
    expect(summary.walls).toBe(src.data.walls.length);
    expect(summary.doors).toBe(src.data.openings.filter((o) => o.kind === 'door').length);
    expect(summary.windows).toBe(src.data.openings.filter((o) => o.kind === 'window').length);
    expect(summary.skipped.filter((s) => s.type !== 'IfcSlab')).toEqual([]);
    const dst = load(plan);
    const L2 = dst.data.levels[0].id;
    expect(wallSegments(dst, L2)).toEqual(wallSegments(src, L));
    expect(totalLength(dst, L2)).toBeCloseTo(totalLength(src, L), 3);
    for (const w of dst.data.walls) {
      const orig = src.data.walls.find((x) => dist(x.a, w.a) < 0.01 && dist(x.b, w.b) < 0.01)!;
      expect(orig).toBeTruthy();
      expect(w.thickness).toBeCloseTo(orig.thickness, 6);
      expect(w.height).toBeCloseTo(orig.height, 6);
    }
    // Every opening comes back at the same place with the same size, sill and swing.
    for (const o of src.data.openings) {
      const a = openingWorld(src, o.id);
      const match = dst.data.openings.map((x) => openingWorld(dst, x.id)).find((b) => dist(a.c, b.c) < 0.01);
      expect(match, `opening ${o.kind} at ${a.c.x},${a.c.y}`).toBeTruthy();
      const b = match!.o!;
      expect(b.kind).toBe(o.kind);
      expect(b.width).toBeCloseTo(o.width, 6);
      expect(b.height).toBeCloseTo(o.height, 6);
      expect(b.sill).toBeCloseTo(o.sill, 6);
      if (o.kind === 'door') expect(doorFacts(dst, b.id)).toEqual(doorFacts(src, o.id));
    }
    // Room names survive.
    const names = (s: PlanStore, lv: string): string[] =>
      s
        .rooms(lv)
        .map((r) => r.tag?.name ?? '')
        .filter(Boolean)
        .sort();
    expect(names(dst, L2)).toEqual(names(src, L));
    expect(dst.data.roomTags.find((t) => t.name === 'Bath')?.type).toBe('bath');
  });

  it('is deterministic and reuses imported GlobalIds', () => {
    const src = load(samplePlan());
    src.data.ifcProjectId = '0b7c1f4e-2d2a-4a6e-9a51-6f1c3e8d9a10';
    const a = exportIfc(src, { timeStamp: new Date(0) }).text;
    const b = exportIfc(src, { timeStamp: new Date(0) }).text;
    expect(a).toBe(b);
    const guidsOf = (t: string, type: string): string[] => [...t.matchAll(new RegExp(`=${type}\\('([^']+)'`, 'g'))].map((m) => m[1]).sort();
    const { plan } = importIfc(a);
    expect(plan.ifcProjectId).toBe(src.data.ifcProjectId);
    const again = exportIfc(load(plan), { timeStamp: new Date(0) }).text;
    expect(guidsOf(again, 'IFCWALL')).toEqual(guidsOf(a, 'IFCWALL'));
    expect(guidsOf(again, 'IFCDOOR')).toEqual(guidsOf(a, 'IFCDOOR'));
    expect(guidsOf(again, 'IFCPROJECT')).toEqual(guidsOf(a, 'IFCPROJECT'));
    // All GlobalIds in a file are unique.
    const all = [...a.matchAll(/=IFC[A-Z]+\('([0-9A-Za-z_$]{22})'/g)].map((m) => m[1]);
    expect(new Set(all).size).toBe(all.length);
  });

  it('keeps floors, elevations, wall types and layer orientation', () => {
    const d = emptyPlan();
    d.wallTypes = [
      {
        id: 'ext-2x6',
        name: '2x6 Siding',
        main: 2,
        use: 'exterior',
        layers: [
          { name: 'Lap Siding', thickness: 0.75, material: 'siding-lap-white', role: 'cladding' },
          { name: 'OSB Sheathing', thickness: 0.5, material: 'osb', role: 'standard' },
          { name: '2x6 Studs', thickness: 5.5, material: 'lumber-spf', role: 'framing', stud: '2x6', spacing: 16, insulation: true },
          { name: 'Drywall', thickness: 0.5, material: 'drywall', role: 'standard' },
        ],
      },
    ];
    const up = addLevel(d, 'above');
    up.name = 'Upper Floor';
    up.height = 102;
    const T = 7.25;
    const ring: Vec2[] = [
      { x: 0, y: 0 },
      { x: 360, y: 0 },
      { x: 360, y: 240 },
      { x: 0, y: 240 },
    ];
    for (const lv of d.levels) for (let i = 0; i < 4; i++) addWall(d, lv.id, ring[i], ring[(i + 1) % 4], T, lv.height, { typeId: 'ext-2x6' } as Partial<Wall>);
    // Reverse one wall's layers (exterior on its right side).
    const flipped = d.walls.find((w) => w.levelId === 'L1' && w.a.y === 240 && w.b.y === 240)!;
    flipped.reverseLayers = true;
    [flipped.a, flipped.b] = [flipped.b, flipped.a];
    flipped.reverseLayers = true;
    const src = load(d);
    const { text } = exportIfc(src, { timeStamp: new Date(0) });
    expect(text).toContain('IFCMATERIALLAYERSETUSAGE');
    const { plan, summary } = importIfc(text);
    expect(summary.levels).toBe(2);
    expect(summary.wallTypes).toBe(1);
    const dst = load(plan);
    expect(dst.data.levels.map((l) => l.name)).toEqual(['Floor 1', 'Upper Floor']);
    expect(dst.data.levels.map((l) => l.elevation)).toEqual(src.data.levels.map((l) => l.elevation));
    expect(dst.data.levels[1].height).toBeCloseTo(102, 6);
    const type = dst.data.wallTypes![0];
    expect(type.layers).toHaveLength(4);
    [0.75, 0.5, 5.5, 0.5].forEach((t, i) => expect(type.layers[i].thickness).toBeCloseTo(t, 9));
    expect(type.layers[2].role).toBe('framing');
    expect(type.layers[0].material).toBe('siding-lap-white');
    // The exterior face is the same side as before for every wall.
    const exteriorSide = (w: Wall): Vec2 => {
      const L = dist(w.a, w.b);
      const left = { x: -(w.b.y - w.a.y) / L, y: (w.b.x - w.a.x) / L };
      const s = w.reverseLayers ? -1 : 1;
      return { x: Math.round(left.x * s), y: Math.round(left.y * s) };
    };
    for (const w of dst.data.walls) {
      expect(w.typeId).toBe(type.id);
      const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
      const orig = src.data.walls.find((x) => x.levelId === (w.levelId === dst.data.levels[0].id ? 'L1' : up.id) && dist({ x: (x.a.x + x.b.x) / 2, y: (x.a.y + x.b.y) / 2 }, mid) < 0.01)!;
      expect(exteriorSide(w)).toEqual(exteriorSide(orig));
    }
  });
});

describe('IFC export of other content', () => {
  it('round-trips the two-story starter: floors, cased openings and rooms', () => {
    const src = load(builtinTemplate('two-story')!.build());
    const { text, counts } = exportIfc(src, { timeStamp: new Date(0) });
    expect(counts.storeys).toBe(2);
    const { plan, summary } = importIfc(text);
    expect(summary.levels).toBe(2);
    expect(summary.openings).toBe(src.data.openings.filter((o) => o.kind === 'opening').length);
    const dst = load(plan);
    src.data.levels.forEach((l, i) => {
      const l2 = dst.data.levels[i];
      expect(l2.elevation).toBeCloseTo(l.elevation, 6);
      expect(l2.height).toBeCloseTo(l.height, 6);
      expect(wallSegments(dst, l2.id)).toEqual(wallSegments(src, l.id));
      expect(dst.rooms(l2.id).map((r) => r.tag?.name).sort()).toEqual(src.rooms(l.id).map((r) => r.tag?.name).sort());
    });
    const kinds = (s: PlanStore): string[] => s.data.openings.map((o) => `${o.kind}:${Math.round(o.width)}`).sort();
    expect(kinds(dst)).toEqual(kinds(src));
  });

  it('writes roof planes as a closed faceted brep under an IfcRoof', () => {
    const d = samplePlan();
    const L = d.levels[0].id;
    d.roofPlanes = [
      {
        id: 'rp1',
        levelId: L,
        outline: [
          { x: -12, y: -12 },
          { x: 540, y: -12 },
          { x: 540, y: 192 },
          { x: -12, y: 192 },
        ],
        baseA: { x: -12, y: -12 },
        baseB: { x: 540, y: -12 },
        up: { x: 0, y: 1 },
        baseHeight: 100,
        pitch: 6,
        thickness: 8,
        holes: [
          [
            { x: 100, y: 60 },
            { x: 130, y: 60 },
            { x: 130, y: 90 },
            { x: 100, y: 90 },
          ],
        ],
      },
    ];
    const { text, counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.roofs).toBe(1);
    const f = parseStep(text);
    const brep = [...f.entities.values()].find((e) => e.type === 'IFCFACETEDBREP')!;
    const shell = f.entities.get((brep.args[0] as { ref: number }).ref)!;
    const faces = shell.args[0] as { ref: number }[];
    // Top + bottom + 4 outer sides + 4 hole sides.
    expect(faces).toHaveLength(10);
    // Every edge of a closed shell is used exactly twice (once in each direction).
    const edges = new Map<string, number>();
    for (const fr of faces) {
      for (const b of f.entities.get(fr.ref)!.args[0] as { ref: number }[]) {
        const loop = f.entities.get((f.entities.get(b.ref)!.args[0] as { ref: number }).ref)!;
        const pts = (loop.args[0] as { ref: number }[]).map((p) => p.ref);
        pts.forEach((p, i) => {
          const q = pts[(i + 1) % pts.length];
          const key = `${p}>${q}`;
          edges.set(key, (edges.get(key) ?? 0) + 1);
        });
      }
    }
    for (const [key, n] of edges) {
      const [p, q] = key.split('>');
      expect(n).toBe(1);
      expect(edges.get(`${q}>${p}`)).toBe(1);
    }
    expect(text).toMatch(/IFCSLAB\('[^']+',#\d+,'Roof Plane 1'.*\.ROOF\.\);/);
    expect(text).toContain('IFCROOF(');
  });

  it('round-trips library objects as boxes with their position, size and rotation', () => {
    const d = samplePlan();
    d.objects.push({ id: 'b1', levelId: d.levels[0].id, catalogId: 'shape-box', x: 120, y: 90, rotation: Math.PI / 6, width: 60, depth: 30, height: 20, elevation: 10, label: 'Bench' });
    const { text, counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.objects).toBe(1);
    const { plan, summary } = importIfc(text);
    expect(summary.objects).toBe(1);
    const o = plan.objects[0];
    expect(o.catalogId).toBe('shape-box');
    expect(o.x).toBeCloseTo(120, 3);
    expect(o.y).toBeCloseTo(90, 3);
    expect(o.width).toBeCloseTo(60, 3);
    expect(o.depth).toBeCloseTo(30, 3);
    expect(o.height).toBeCloseTo(20, 3);
    expect(o.elevation).toBeCloseTo(10, 3);
    expect(o.rotation).toBeCloseTo(Math.PI / 6, 6);
    expect(o.label).toBe('Bench');
  });

  it('skips invisible room dividers', () => {
    const d = samplePlan();
    const w = d.walls[d.walls.length - 1];
    w.kind = 'divider';
    const { counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.skipped).toBe(1);
    expect(counts.walls).toBe(d.walls.length - 1);
  });
});

// ---------------------------------------------------------------------------
// A hand-written file in the style of Revit / ArchiCAD IFC2x3 exports:
// millimetres, a site/building/storey placement chain, rectangle-profile walls
// on their centrelines, a wall drawn on its outer face (offset reference line)
// with a layer set, a butt-jointed wall with no axis, a door and a window
// through IfcRelVoidsElement/IfcRelFillsElement, a space, and a column.

const REVIT_STYLE = `ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [CoordinationView_V2.0]'),'2;1');
FILE_NAME('house.ifc','2024-05-01T10:00:00',(''),(''),'The EXPRESS Data Manager Version 5.02.0100.07 : 28 Aug 2013','20230901_1515(x64) - Exporter 24.1.0.0 - Default UI','');
FILE_SCHEMA(('IFC2X3'));
ENDSEC;

DATA;
#1= IFCORGANIZATION($,'Autodesk Revit 2024 (ENU)',$,$,$);
#5= IFCAPPLICATION(#1,'2024','Autodesk Revit 2024 (ENU)','Revit');
#6= IFCCARTESIANPOINT((0.,0.,0.));
#9= IFCCARTESIANPOINT((0.,0.));
#11= IFCDIRECTION((1.,0.,0.));
#13= IFCDIRECTION((0.,1.,0.));
#15= IFCDIRECTION((0.,0.,1.));
#17= IFCDIRECTION((-1.,0.,0.));
#20= IFCAXIS2PLACEMENT3D(#6,$,$);
#30= IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#31= IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#32= IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);
#33= IFCUNITASSIGNMENT((#30,#31,#32));
#40= IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,0.01,#20,$);
#41= IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Axis','Model',*,*,*,*,#40,$,.GRAPH_VIEW.,$);
#42= IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#40,$,.MODEL_VIEW.,$);
#50= IFCPROJECT('2nxdYVZXL0xBvM$5OJb3z6',$,'Project Number',$,$,'Lake House','Project Status',(#40),#33);
#60= IFCLOCALPLACEMENT($,#20);
#61= IFCSITE('2nxdYVZXL0xBvM$5OJb3z7',$,'Default',$,'',#60,$,$,.ELEMENT.,(42,21,31,181945),(-71,-3,-24,-263305),0.,$,$);
#62= IFCAXIS2PLACEMENT3D(#6,$,$);
#63= IFCLOCALPLACEMENT(#60,#62);
#64= IFCBUILDING('2nxdYVZXL0xBvM$5OJb3z8',$,'',$,$,#63,$,'',.ELEMENT.,$,$,$);
#70= IFCLOCALPLACEMENT(#63,#20);
#71= IFCBUILDINGSTOREY('2nxdYVZXL0xBvM$5OJb3z9',$,'Level 1',$,$,#70,$,'Level 1',.ELEMENT.,0.);
#72= IFCCARTESIANPOINT((0.,0.,3000.));
#73= IFCAXIS2PLACEMENT3D(#72,$,$);
#74= IFCLOCALPLACEMENT(#63,#73);
#75= IFCBUILDINGSTOREY('2nxdYVZXL0xBvM$5OJb3zA',$,'Level 2',$,$,#74,$,'Level 2',.ELEMENT.,3000.);
#80= IFCRELAGGREGATES('0nxdYVZXL0xBvM$5OJb3z1',$,$,$,#50,(#61));
#81= IFCRELAGGREGATES('0nxdYVZXL0xBvM$5OJb3z2',$,$,$,#61,(#64));
#82= IFCRELAGGREGATES('0nxdYVZXL0xBvM$5OJb3z3',$,$,$,#64,(#71,#75));

/* South wall: centreline location line, rectangle body */
#100= IFCLOCALPLACEMENT(#70,#20);
#101= IFCCARTESIANPOINT((6000.,0.));
#102= IFCPOLYLINE((#9,#101));
#103= IFCSHAPEREPRESENTATION(#41,'Axis','Curve2D',(#102));
#104= IFCCARTESIANPOINT((3000.,0.));
#105= IFCAXIS2PLACEMENT2D(#104,#11);
#106= IFCRECTANGLEPROFILEDEF(.AREA.,$,#105,6000.,200.);
#107= IFCEXTRUDEDAREASOLID(#106,#20,#15,2700.);
#108= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#107));
#109= IFCPRODUCTDEFINITIONSHAPE($,$,(#103,#108));
#110= IFCWALLSTANDARDCASE('1Wn8EU2Wv0jBX3zv$QWAll',$,'Basic Wall:Generic - 200mm:301',$,'Basic Wall:Generic - 200mm',#100,#109,'301');

/* East wall */
#120= IFCCARTESIANPOINT((6000.,0.,0.));
#121= IFCAXIS2PLACEMENT3D(#120,#15,#13);
#122= IFCLOCALPLACEMENT(#70,#121);
#123= IFCCARTESIANPOINT((4000.,0.));
#124= IFCPOLYLINE((#9,#123));
#125= IFCSHAPEREPRESENTATION(#41,'Axis','Curve2D',(#124));
#126= IFCCARTESIANPOINT((2000.,0.));
#127= IFCAXIS2PLACEMENT2D(#126,#11);
#128= IFCRECTANGLEPROFILEDEF(.AREA.,$,#127,4000.,200.);
#129= IFCEXTRUDEDAREASOLID(#128,#20,#15,2700.);
#130= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#129));
#131= IFCPRODUCTDEFINITIONSHAPE($,$,(#125,#130));
#132= IFCWALLSTANDARDCASE('1Wn8EU2Wv0jBX3zv$QWAlm',$,'Basic Wall:Generic - 200mm:302',$,$,#122,#131,'302');

/* North wall: ArchiCAD-style reference line on the outer face, two layers */
#140= IFCCARTESIANPOINT((6000.,4100.,0.));
#141= IFCAXIS2PLACEMENT3D(#140,#15,#17);
#142= IFCLOCALPLACEMENT(#70,#141);
#143= IFCPOLYLINE((#9,#101));
#144= IFCSHAPEREPRESENTATION(#41,'Axis','Curve2D',(#143));
#145= IFCCARTESIANPOINT((0.,200.));
#146= IFCCARTESIANPOINT((6000.,200.));
#147= IFCPOLYLINE((#9,#101,#146,#145,#9));
#148= IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#147);
#149= IFCEXTRUDEDAREASOLID(#148,#20,#15,2700.);
#150= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#149));
#151= IFCPRODUCTDEFINITIONSHAPE($,$,(#144,#150));
#152= IFCWALLSTANDARDCASE('1Wn8EU2Wv0jBX3zv$QWAln',$,'Brick on Block',$,$,#142,#151,$);
#153= IFCMATERIAL('Brick, Common');
#154= IFCMATERIAL('Concrete Masonry Units');
#155= IFCMATERIALLAYER(#153,100.,$);
#156= IFCMATERIALLAYER(#154,100.,$);
#157= IFCMATERIALLAYERSET((#155,#156),'Brick on Block 200');
#158= IFCMATERIALLAYERSETUSAGE(#157,.AXIS2.,.POSITIVE.,0.);
#159= IFCRELASSOCIATESMATERIAL('2Wn8EU2Wv0jBX3zv$QWAln',$,$,$,(#152),#158);

/* West wall: butt-jointed between the inside faces, no axis */
#160= IFCCARTESIANPOINT((-100.,100.));
#161= IFCCARTESIANPOINT((100.,100.));
#162= IFCCARTESIANPOINT((100.,3900.));
#163= IFCCARTESIANPOINT((-100.,3900.));
#164= IFCPOLYLINE((#160,#161,#162,#163,#160));
#165= IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#164);
#166= IFCEXTRUDEDAREASOLID(#165,#20,#15,2700.);
#167= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#166));
#168= IFCPRODUCTDEFINITIONSHAPE($,$,(#167));
#169= IFCLOCALPLACEMENT(#70,#20);
#170= IFCWALL('1Wn8EU2Wv0jBX3zv$QWAlo',$,'West',$,$,#169,#168,$);

/* Door in the south wall: opening 1500..2400, 2100 high */
#200= IFCCARTESIANPOINT((1500.,-200.,0.));
#201= IFCAXIS2PLACEMENT3D(#200,$,$);
#202= IFCLOCALPLACEMENT(#100,#201);
#203= IFCCARTESIANPOINT((450.,200.));
#204= IFCAXIS2PLACEMENT2D(#203,#11);
#205= IFCRECTANGLEPROFILEDEF(.AREA.,$,#204,900.,400.);
#206= IFCEXTRUDEDAREASOLID(#205,#20,#15,2100.);
#207= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#206));
#208= IFCPRODUCTDEFINITIONSHAPE($,$,(#207));
#209= IFCOPENINGELEMENT('3Wn8EU2Wv0jBX3zv$QWAl1',$,'Opening',$,$,#202,#208,$);
#210= IFCRELVOIDSELEMENT('3Wn8EU2Wv0jBX3zv$QWAl2',$,$,$,#110,#209);
#211= IFCLOCALPLACEMENT(#202,#20);
#212= IFCDOOR('3Wn8EU2Wv0jBX3zv$QWAl3',$,'Single-Flush:0915 x 2134mm:401',$,$,#211,$,'401',2100.,900.);
#213= IFCRELFILLSELEMENT('3Wn8EU2Wv0jBX3zv$QWAl4',$,$,$,#209,#212);

/* Window in the east wall: 1000..2200 along it, sill 900, 1200 high */
#220= IFCCARTESIANPOINT((1000.,-200.,900.));
#221= IFCAXIS2PLACEMENT3D(#220,$,$);
#222= IFCLOCALPLACEMENT(#122,#221);
#223= IFCCARTESIANPOINT((600.,200.));
#224= IFCAXIS2PLACEMENT2D(#223,#11);
#225= IFCRECTANGLEPROFILEDEF(.AREA.,$,#224,1200.,400.);
#226= IFCEXTRUDEDAREASOLID(#225,#20,#15,1200.);
#227= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#226));
#228= IFCPRODUCTDEFINITIONSHAPE($,$,(#227));
#229= IFCOPENINGELEMENT('3Wn8EU2Wv0jBX3zv$QWAl5',$,'Opening',$,$,#222,#228,$);
#230= IFCRELVOIDSELEMENT('3Wn8EU2Wv0jBX3zv$QWAl6',$,$,$,#132,#229);
#231= IFCWINDOW('3Wn8EU2Wv0jBX3zv$QWAl7',$,'Fixed:1200 x 1200mm:402',$,$,#222,$,'402',1200.,1200.);
#232= IFCRELFILLSELEMENT('3Wn8EU2Wv0jBX3zv$QWAl8',$,$,$,#229,#231);

/* A space and a column */
#240= IFCCARTESIANPOINT((3000.,2000.));
#241= IFCAXIS2PLACEMENT2D(#240,#11);
#242= IFCRECTANGLEPROFILEDEF(.AREA.,$,#241,5800.,3800.);
#243= IFCEXTRUDEDAREASOLID(#242,#20,#15,2700.);
#244= IFCSHAPEREPRESENTATION(#42,'Body','SweptSolid',(#243));
#245= IFCPRODUCTDEFINITIONSHAPE($,$,(#244));
#246= IFCLOCALPLACEMENT(#70,#20);
#247= IFCSPACE('0Wn8EU2Wv0jBX3zv$QWAl9',$,'101',$,$,#246,#245,'Living Room',.ELEMENT.,.INTERNAL.,$);
#248= IFCRELAGGREGATES('0Wn8EU2Wv0jBX3zv$QWAlA',$,$,$,#71,(#247));
#250= IFCCOLUMN('0Wn8EU2Wv0jBX3zv$QWAlB',$,'Column',$,$,#100,$,$);

#290= IFCRELCONTAINEDINSPATIALSTRUCTURE('0Wn8EU2Wv0jBX3zv$QWAlC',$,$,$,(#110,#132,#152,#170,#212,#231,#250),#71);
ENDSEC;

END-ISO-10303-21;
`;

describe('IFC import of a Revit/ArchiCAD-style file', () => {
  const MM = 1 / 25.4;
  const { plan, summary } = importIfc(REVIT_STYLE);
  const store = load(plan);
  const L = store.data.levels[0].id;

  it('reads the header, units and storeys', () => {
    expect(summary.schema).toBe('IFC2X3');
    expect(summary.application).toContain('Revit');
    expect(summary.units).toBe('millimetres');
    expect(summary.projectName).toBe('Lake House');
    // Level 2 has nothing on it and is dropped.
    expect(store.data.levels).toHaveLength(1);
    expect(store.data.levels[0].name).toBe('Level 1');
  });

  it('joins the four walls into one room on their centrelines', () => {
    expect(summary.walls).toBe(4);
    const rooms = store.rooms(L);
    expect(rooms).toHaveLength(1);
    expect(rooms[0].tag?.name).toBe('Living Room');
    expect(rooms[0].tag?.type).toBe('living');
    // Centreline rectangle 6000 x 4000 mm.
    const xs = store.data.walls.flatMap((w) => [w.a.x, w.b.x]);
    const ys = store.data.walls.flatMap((w) => [w.a.y, w.b.y]);
    expect(Math.min(...xs)).toBeCloseTo(0, 2);
    expect(Math.max(...xs)).toBeCloseTo(6000 * MM, 2);
    expect(Math.min(...ys)).toBeCloseTo(-4000 * MM, 2);
    expect(Math.max(...ys)).toBeCloseTo(0, 2);
    for (const w of store.data.walls) {
      expect(w.thickness).toBeCloseTo(200 * MM, 2);
      expect(w.height).toBeCloseTo(2700 * MM, 2);
    }
  });

  it('makes a wall type from the layer set with the brick outside', () => {
    expect(summary.wallTypes).toBe(1);
    const type = store.data.wallTypes![0];
    expect(type.layers.map((l) => l.material)).toEqual(['brick-red', 'block-concrete']);
    const north = store.data.walls.find((w) => w.typeId === type.id)!;
    // Exterior (first layer) faces north: plan -y.
    const L2 = dist(north.a, north.b);
    const left = { x: -(north.b.y - north.a.y) / L2, y: (north.b.x - north.a.x) / L2 };
    const ext = north.reverseLayers ? { x: -left.x, y: -left.y } : left;
    expect(ext.y).toBeLessThan(-0.99);
  });

  it('places the door and window in their walls', () => {
    expect(summary.doors).toBe(1);
    expect(summary.windows).toBe(1);
    const door = store.data.openings.find((o) => o.kind === 'door')!;
    const dw = store.wall(door.wallId)!;
    expect(dw.a.y).toBeCloseTo(0, 2);
    expect(door.width).toBeCloseTo(900 * MM, 2);
    expect(door.height).toBeCloseTo(2100 * MM, 2);
    expect(door.sill).toBe(0);
    const doorCenterX = dw.a.x + Math.sign(dw.b.x - dw.a.x) * door.offset;
    expect(doorCenterX).toBeCloseTo(1950 * MM, 2);
    const win = store.data.openings.find((o) => o.kind === 'window')!;
    const ww = store.wall(win.wallId)!;
    expect(ww.a.x).toBeCloseTo(6000 * MM, 2);
    expect(win.sill).toBeCloseTo(900 * MM, 2);
    expect(win.width).toBeCloseTo(1200 * MM, 2);
    const winCenterY = ww.a.y + Math.sign(ww.b.y - ww.a.y) * win.offset;
    expect(winCenterY).toBeCloseTo(-1600 * MM, 2);
  });

  it('reports what it skipped', () => {
    expect(summary.skipped).toEqual([{ type: 'IfcColumn', count: 1, reason: 'structural members are not imported' }]);
  });
});
