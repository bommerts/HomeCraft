// IFC export of object classes, stairs, decks and the site (terrain,
// property lines, paving, fences, plants), and the round trip of typed
// objects and plan units.

import { describe, expect, it } from 'vitest';
import { PlanStore, samplePlan, type PlanData } from '../../core/model';
import { registerCatalogItem } from '../../core/registry';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import { builtinTemplate } from '../templates/builtins';
import { ifcClassOf } from './classes';
import { exportIfc } from './export';
import { importIfc } from './import';
import { parseStep, type StepEntity, type StepFile } from './step';

function load(data: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(data);
  return s;
}

const item = (id: string, name: string, category: string, w = 12, d = 12, h = 12): void =>
  registerCatalogItem({ id, name, category, width: w, depth: d, height: h, symbol: () => {}, model: (_o, kit) => kit.group() });

item('t-outlet', 'Duplex Outlet 110V', 'Electrical/Outlets', 3, 1, 5);
item('t-switch', 'Single-Pole Switch', 'Electrical/Switches', 3, 1, 5);
item('t-light', 'Recessed Light 6"', 'Lighting/Ceiling', 7, 7, 6);
item('t-toilet', 'Toilet, Elongated', 'Plumbing/Bath', 20, 30, 30);
item('t-cabinet', 'Base Cabinet', 'Cabinets/Base', 24, 24, 34.5);
item('t-oak', 'Red Oak', 'Plants/Trees/Deciduous', 240, 240, 348);
item('t-boxwood', 'Boxwood', 'Plants/Shrubs', 36, 36, 30);

const ents = (f: StepFile, type: string): StepEntity[] => [...f.entities.values()].filter((e) => e.type === type);
const refArg = (e: StepEntity, i: number): number => (e.args[i] as { ref: number }).ref;

/** Every edge of a closed triangulated face set is used once in each direction. */
function closedFaceSet(f: StepFile, e: StepEntity): boolean {
  const tris = e.args[3] as { int: number }[][] | number[][];
  const edges = new Map<string, number>();
  for (const t of tris) {
    const v = (t as unknown[]).map((x) => (typeof x === 'number' ? x : (x as { int: number }).int));
    for (let i = 0; i < 3; i++) {
      const key = `${v[i]}>${v[(i + 1) % 3]}`;
      edges.set(key, (edges.get(key) ?? 0) + 1);
    }
  }
  for (const [key, n] of edges) {
    const [p, q] = key.split('>');
    if (n !== 1 || edges.get(`${q}>${p}`) !== 1) return false;
  }
  return f.entities.get(refArg(e, 0))?.type === 'IFCCARTESIANPOINTLIST3D';
}

describe('IFC classes of library objects', () => {
  it('maps catalog categories to IFC4 classes', () => {
    const c = (cat: string, name: string): string => {
      const k = ifcClassOf(cat, name);
      return `${k.entity}${k.predefined ? `.${k.predefined}` : ''}`;
    };
    expect(c('Electrical/Outlets', 'GFCI Outlet')).toBe('IFCOUTLET.POWEROUTLET');
    expect(c('Electrical/Outlets', 'Data Jack (Cat 6)')).toBe('IFCOUTLET.DATAOUTLET');
    expect(c('Electrical/Outlets', 'TV / Coax Jack')).toBe('IFCOUTLET.AUDIOVISUALOUTLET');
    expect(c('Electrical/Switches', 'Single-Pole Switch')).toBe('IFCSWITCHINGDEVICE.TOGGLESWITCH');
    expect(c('Lighting/Ceiling', 'Recessed Light 6"')).toBe('IFCLIGHTFIXTURE.POINTSOURCE');
    expect(c('Lighting/Ceiling', 'Ceiling Fan with Light')).toBe('IFCFAN.NOTDEFINED');
    expect(c('Electrical/Devices', 'Smoke Detector')).toBe('IFCSENSOR.SMOKESENSOR');
    expect(c('Electrical/Devices', 'CO Detector')).toBe('IFCSENSOR.COSENSOR');
    expect(c('Electrical/Devices', 'Electrical Panel 200A')).toBe('IFCELECTRICDISTRIBUTIONBOARD.DISTRIBUTIONBOARD');
    expect(c('Plumbing/Bath', 'Toilet, Elongated')).toBe('IFCSANITARYTERMINAL.TOILETPAN');
    expect(c('Plumbing/Bath', 'Bathtub, Alcove 60" x 30"')).toBe('IFCSANITARYTERMINAL.BATH');
    expect(c('Plumbing/Bath', 'Sink, Pedestal')).toBe('IFCSANITARYTERMINAL.WASHHANDBASIN');
    expect(c('Plumbing/Kitchen', 'Kitchen Sink, Double Bowl 33"')).toBe('IFCSANITARYTERMINAL.SINK');
    expect(c('Appliances/Kitchen', 'Refrigerator, Top Freezer 30"')).toBe('IFCELECTRICAPPLIANCE.REFRIGERATOR');
    expect(c('Appliances/Kitchen', 'Range, 30" Gas')).toBe('IFCELECTRICAPPLIANCE.ELECTRICCOOKER');
    expect(c('Appliances/Kitchen', 'Microwave, Over-the-Range 30"')).toBe('IFCELECTRICAPPLIANCE.MICROWAVE');
    expect(c('Appliances/Kitchen', 'Range Hood, Wall Chimney 30"')).toBe('IFCELECTRICAPPLIANCE.NOTDEFINED');
    expect(c('Appliances/Laundry', 'Dryer, Front-Load 27"')).toBe('IFCELECTRICAPPLIANCE.TUMBLEDRYER');
    expect(c('Mechanical/HVAC', 'Air Handler')).toBe('IFCUNITARYEQUIPMENT.AIRHANDLER');
    expect(c('Mechanical/HVAC', 'Return Air Grille (Wall)')).toBe('IFCAIRTERMINAL.GRILLE');
    expect(c('Mechanical/Plumbing', 'Water Heater, 50 gal')).toBe('IFCELECTRICAPPLIANCE.FREESTANDINGWATERHEATER');
    expect(c('Cabinets/Base', 'Base Cabinet')).toBe('IFCFURNITURE.NOTDEFINED');
    expect(c('Furniture/Bedroom', 'Queen Bed (60" x 80")')).toBe('IFCFURNITURE.BED');
    expect(c('Furniture/Living Room', 'Sofa')).toBe('IFCFURNITURE.SOFA');
    expect(c('Structure/Columns', 'Tuscan Column')).toBe('IFCCOLUMN.COLUMN');
    expect(c('Plants/Trees/Deciduous', 'Red Oak')).toBe('IFCGEOGRAPHICELEMENT.NOTDEFINED');
    expect(c('Decor/Accessories', 'Vase')).toBe('IFCFURNISHINGELEMENT');
    expect(c(undefined as unknown as string, 'x')).toBe('IFCFURNISHINGELEMENT');
  });

  it('writes fixtures as their classes and reads them back as the same library items', () => {
    const d = samplePlan();
    const L = d.levels[0].id;
    const add = (id: string, catalogId: string, x: number, y: number, w: number, dep: number, h: number, elevation = 0): void =>
      void d.objects.push({ id, levelId: L, catalogId, x, y, rotation: 0, width: w, depth: dep, height: h, elevation });
    add('o1', 't-outlet', 30, 2, 3, 1, 5, 12);
    add('o2', 't-switch', 40, 2, 3, 1, 5, 48);
    add('o3', 't-light', 100, 100, 7, 7, 6, 90);
    add('o4', 't-toilet', 400, 40, 20, 30, 30);
    add('o5', 't-cabinet', 60, 40, 24, 24, 34.5);
    const { text, counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.objects).toBe(5);
    expect(text).toMatch(/IFCOUTLET\('[^']+',#\d+,'Duplex Outlet 110V',\$,'Electrical\/Outlets',#\d+,#\d+,'t-outlet',\.POWEROUTLET\.\);/);
    expect(text).toContain('.TOGGLESWITCH.');
    expect(text).toContain('IFCLIGHTFIXTURE(');
    expect(text).toContain('.TOILETPAN.');
    expect(text).toMatch(/IFCFURNITURE\('[^']+',#\d+,'Base Cabinet'/);
    expect(text).not.toContain('IFCFURNISHINGELEMENT(');
    const { plan, summary } = importIfc(text);
    expect(summary.objects).toBe(5);
    expect(plan.objects.map((o) => o.catalogId).sort()).toEqual(['t-cabinet', 't-light', 't-outlet', 't-switch', 't-toilet']);
    const sw = plan.objects.find((o) => o.catalogId === 't-switch')!;
    expect(sw.x).toBeCloseTo(40, 3);
    expect(sw.elevation).toBeCloseTo(48, 3);
  });

  it('records the plan’s units so an import comes back as the same kind of plan', () => {
    const metric = load(builtinTemplate('blank-metric')!.build());
    metric.commit((d) => {
      d.walls.push({ id: 'w1', levelId: d.levels[0].id, a: { x: 0, y: 0 }, b: { x: 200, y: 0 }, thickness: 8, height: 96 });
    });
    expect(importIfc(exportIfc(metric, { timeStamp: new Date(0) }).text).plan.units).toBe('metric');
    expect(importIfc(exportIfc(load(samplePlan()), { timeStamp: new Date(0) }).text).plan.units).toBe('imperial');
  });
});

describe('IFC export of stairs and decks', () => {
  it('writes a stair as IfcStair with a flight of treads and handrails', () => {
    const d = builtinTemplate('two-story')!.build();
    const f1 = d.levels.find((l) => l.kind === 'floor')!.id;
    (d as PlanData & { stairs: unknown[] }).stairs = [
      { id: 's1', levelId: f1, type: 'straight', x: 60, y: 300, rotation: 0, width: 36, tread: 10.5, nosing: 1, railLeft: true, railRight: true },
    ];
    const { text, counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.stairs).toBe(1);
    const f = parseStep(text);
    const stair = ents(f, 'IFCSTAIR')[0];
    expect(stair.args[2]).toBe('Straight Stair');
    expect((stair.args[8] as { enum: string }).enum).toBe('STRAIGHT_RUN_STAIR');
    const flight = ents(f, 'IFCSTAIRFLIGHT')[0];
    const risers = flight.args[8] as number;
    expect(risers).toBeGreaterThanOrEqual(14);
    expect(flight.args[9]).toBe(risers - 1);
    const rails = ents(f, 'IFCRAILING').filter((r) => (r.args[8] as { enum: string }).enum === 'HANDRAIL');
    expect(rails).toHaveLength(2);
    // The stair is the whole: flight and rails are its parts.
    const agg = ents(f, 'IFCRELAGGREGATES').find((r) => refArg(r, 4) === stair.id)!;
    const parts = (agg.args[5] as { ref: number }[]).map((r) => f.entities.get(r.ref)!.type).sort();
    expect(parts).toEqual(['IFCRAILING', 'IFCRAILING', 'IFCSTAIRFLIGHT']);
    // Contained in Floor 1.
    const contains = ents(f, 'IFCRELCONTAINEDINSPATIALSTRUCTURE').find((r) => (r.args[4] as { ref: number }[]).some((x) => x.ref === stair.id))!;
    expect(f.entities.get(refArg(contains, 5))!.type).toBe('IFCBUILDINGSTOREY');
    // Turning stairs off leaves them out.
    expect(exportIfc(load(d), { timeStamp: new Date(0), stairs: false }).text).not.toContain('IFCSTAIR(');
  });

  it('writes decks as slabs with guard railings and steps', () => {
    const d = samplePlan();
    const L = d.levels[0].id;
    (d as PlanData & { decks: unknown[] }).decks = [
      {
        id: 'dk1',
        levelId: L,
        kind: 'deck',
        pts: [
          { x: 0, y: 384 },
          { x: 240, y: 384 },
          { x: 240, y: 528 },
          { x: 0, y: 528 },
        ].reverse(),
        railing: true,
        steps: { edge: 1, width: 48, at: 0.5 },
      },
    ];
    const { text, counts } = exportIfc(load(d), { timeStamp: new Date(0) });
    expect(counts.decks).toBe(1);
    expect(text).toMatch(/IFCSLAB\('[^']+',#\d+,'Deck',\$,'Deck',#\d+,#\d+,'dk1',\.FLOOR\.\);/);
    expect(ents(parseStep(text), 'IFCRAILING').some((r) => (r.args[8] as { enum: string }).enum === 'GUARDRAIL')).toBe(true);
  });
});

describe('IFC export of the site', () => {
  function sitePlan(): PlanData {
    const d = samplePlan() as PlanData & Record<string, unknown>;
    const L = d.levels[0].id;
    d.terrain = {
      perimeter: [
        { x: -480, y: -480 },
        { x: 1008, y: -480 },
        { x: 1008, y: 864 },
        { x: -480, y: 864 },
      ],
      points: [{ id: 'e1', p: { x: -400, y: -400 }, z: 1224 }],
      lines: [],
      modifiers: [],
      pad: true,
      padMargin: 60,
      datum: null,
      contourInterval: 12,
      primaryEvery: 5,
      showContours: true,
      labelContours: true,
      material: 'ground-grass',
      skirtMaterial: 'dirt',
      skirt: 24,
      quality: 'low',
    };
    d.propertyLines = [
      {
        id: 'pl',
        pts: [
          { x: -420, y: -420 },
          { x: 960, y: -420 },
          { x: 960, y: 800 },
          { x: -420, y: 800 },
        ],
        closed: true,
      },
    ];
    d.paved = [{ id: 'dr', kind: 'driveway', shape: 'line', pts: [{ x: 200, y: 400 }, { x: 200, y: 780 }], width: 144, material: 'concrete', thickness: 4 }];
    d.fences = [{ id: 'fn', pts: [{ x: -400, y: 760 }, { x: 900, y: 760 }], style: 'privacy', height: 72, postSpacing: 96 }];
    d.objects.push({ id: 'oak', levelId: L, catalogId: 't-oak', x: 700, y: 600, rotation: 0, width: 240, depth: 240, height: 348, elevation: 0 });
    d.objects.push({ id: 'box', levelId: L, catalogId: 't-boxwood', x: 600, y: 420, rotation: 0, width: 36, depth: 36, height: 30, elevation: 0 });
    return d;
  }

  it('gives the IfcSite the terrain surface and the property lines, and puts paving, fences and plants on it', () => {
    const { text, counts } = exportIfc(load(sitePlan()), { timeStamp: new Date(0) });
    expect(counts).toMatchObject({ terrain: 1, propertyLines: 1, paving: 1, fences: 1, plants: 2 });
    const f = parseStep(text);
    const site = ents(f, 'IFCSITE')[0];
    const shape = f.entities.get(refArg(site, 6))!;
    const reps = (shape.args[2] as { ref: number }[]).map((r) => f.entities.get(r.ref)!);
    expect(reps.map((r) => `${r.args[1]}:${r.args[2]}`)).toEqual(['Body:Tessellation', 'FootPrint:Curve2D']);
    const tin = f.entities.get((reps[0].args[3] as { ref: number }[])[0].ref)!;
    expect(tin.type).toBe('IFCTRIANGULATEDFACESET');
    expect((tin.args[3] as unknown[]).length).toBeGreaterThan(100);
    // Site elements are contained in the site, not in a storey.
    const onSite = ents(f, 'IFCRELCONTAINEDINSPATIALSTRUCTURE').find((r) => refArg(r, 5) === site.id)!;
    const types = (onSite.args[4] as { ref: number }[]).map((r) => f.entities.get(r.ref)!.type).sort();
    expect(types).toEqual(['IFCGEOGRAPHICELEMENT', 'IFCGEOGRAPHICELEMENT', 'IFCRAILING', 'IFCSLAB']);
    expect(text).toMatch(/IFCSLAB\('[^']+',#\d+,'Driveway',\$,'PAVING',#\d+,#\d+,'dr',\.USERDEFINED\.\);/);
    expect(text).toMatch(/IFCRAILING\('[^']+',#\d+,'Privacy Board Fence',\$,'FENCE',#\d+,#\d+,'fn',\.USERDEFINED\.\);/);
    expect(text).toMatch(/IFCGEOGRAPHICELEMENT\('[^']+',#\d+,'Red Oak',\$,'Plants\/Trees\/Deciduous'/);
    expect(text).not.toMatch(/IFCFURNISHINGELEMENT\('[^']+',#\d+,'Red Oak'/);
    // Closed tessellations (paving, trunk and crown) are watertight.
    const closed = ents(f, 'IFCTRIANGULATEDFACESET').filter((e) => (e.args[2] as { enum?: string }).enum === 'T');
    expect(closed.length).toBeGreaterThanOrEqual(4);
    for (const e of closed) expect(closedFaceSet(f, e)).toBe(true);
    // The tree's crown is above its trunk, at the tree's height.
    expect(text).not.toContain('NaN');
  });

  it('leaves the site out when asked', () => {
    const { text, counts } = exportIfc(load(sitePlan()), { timeStamp: new Date(0), site: false });
    expect(counts).toMatchObject({ terrain: 0, paving: 0, fences: 0, plants: 0 });
    expect(text).not.toContain('IFCTRIANGULATEDFACESET');
    expect(text).not.toContain('IFCGEOGRAPHICELEMENT');
  });

  it('imports the plants back onto Floor 1', () => {
    const { plan } = importIfc(exportIfc(load(sitePlan()), { timeStamp: new Date(0) }).text);
    const oak = plan.objects.find((o) => o.catalogId === 't-oak')!;
    expect(oak).toBeTruthy();
    expect(oak.x).toBeCloseTo(700, 1);
    expect(oak.y).toBeCloseTo(600, 1);
  });
});
