// Built-in templates, plan units, user templates (library and files), My
// Defaults, Reset to Defaults and thumbnails (no DOM).

import { describe, expect, it } from 'vitest';
import { PlanStore, emptyPlan, samplePlan, type PlanData } from '../../core/model';
import { formatLength, setMetricDecimals, setUnitSystem } from '../../core/units';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import '../wall-types/hooks';
import { BUILTIN_TEMPLATES, FLOOR_STRUCTURE, METRIC_EXTERIOR, METRIC_INTERIOR, METRIC_SETTINGS, PLATE_8, PLATE_9, builtinTemplate, metricWallTypes } from './builtins';
import { defaultDisplay, inferUnits, migrateUnits, normalizeDisplay } from './plan-units';
import { describeReset, resetToDefaults, type RoomInfo } from './reset';
import {
  TEMPLATES_KEY,
  TemplateLibrary,
  applyDefaults,
  deepMerge,
  forgetMyDefaults,
  loadMyDefaults,
  memoryAsyncStore,
  parseTemplateFile,
  planFromTemplate,
  saveMyDefaults,
  templateFileName,
  templateFileText,
  templateFromPlan,
  type KeyValueStore,
  type UserTemplate,
} from './storage';
import { planStats, planThumbnail } from './thumbnail';

function memoryStore(): KeyValueStore & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => void data.set(k, v),
    removeItem: (k) => void data.delete(k),
  };
}

function load(plan: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(JSON.parse(JSON.stringify(plan)));
  return s;
}

const mm = (inches: number): number => Math.round(inches * 25.4);

describe('built-in templates', () => {
  it('has the expected templates', () => {
    expect(BUILTIN_TEMPLATES.map((t) => t.id)).toEqual(['blank', 'blank-8ft', 'blank-metric', 'ranch', 'two-story', 'cottage', 'garage']);
    expect(builtinTemplate('blank-metric')?.units).toBe('metric');
    for (const t of BUILTIN_TEMPLATES) expect(t.build().units).toBe(t.units);
  });

  for (const t of BUILTIN_TEMPLATES) {
    it(`"${t.name}" loads cleanly, with every door, window and room tag in place`, () => {
      const plan = t.build();
      const openings = plan.openings.length;
      const tags = plan.roomTags.length;
      const s = load(plan);
      expect(s.data.openings).toHaveLength(openings);
      // Every tag is inside a detected room.
      const tagged = s.data.levels.flatMap((l) => s.rooms(l.id)).filter((r) => r.tag).length;
      expect(tagged).toBe(tags);
      // Openings fit their walls (normalization did not have to shrink them).
      for (const o of plan.openings) expect(s.opening(o.id)!.width).toBeCloseTo(o.width, 6);
      // Survives a save/load round trip unchanged.
      const again = load(JSON.parse(JSON.stringify(s.data)));
      expect(again.data).toEqual(s.data);
      // A new copy each time.
      expect(t.build()).not.toBe(t.build());
    });
  }

  it("uses Chief's template heights: 9' or 8' plates over a 12 5/8\" floor", () => {
    const blank = builtinTemplate('blank')!.build();
    expect(blank.settings.ceilingHeight).toBe(PLATE_9);
    expect(blank.settings.floorThickness).toBe(FLOOR_STRUCTURE);
    expect(blank.levels[0].height).toBe(109.125);
    expect(blank.levels[0].floorThickness).toBe(12.625);
    expect(builtinTemplate('blank-8ft')!.build().levels[0].height).toBe(PLATE_8);
    // A new floor of a blank plan sits at 109 1/8" + 12 5/8" = 121 3/4".
    const two = load(builtinTemplate('two-story')!.build());
    expect(two.data.levels.filter((l) => l.kind === 'floor').map((l) => l.height)).toEqual([PLATE_9, PLATE_8]);
    const f2 = two.data.levels.find((l) => l.name === 'Floor 2')!;
    expect(f2.elevation).toBeCloseTo(PLATE_9 + FLOOR_STRUCTURE, 6);
    // Walls were drawn at their floor's height.
    for (const w of two.data.walls.filter((x) => x.levelId === f2.id)) expect(w.height).toBe(PLATE_8);
  });

  it('builds a two-story house with rooms on both floors', () => {
    const s = load(builtinTemplate('two-story')!.build());
    const floors = s.data.levels.filter((l) => l.kind === 'floor');
    expect(floors).toHaveLength(2);
    for (const l of floors) {
      expect(s.rooms(l.id).length).toBeGreaterThanOrEqual(6);
      expect(s.exteriorWalls(l.id).length).toBeGreaterThanOrEqual(4);
    }
    expect(s.data.openings.filter((o) => o.kind === 'door').length).toBeGreaterThanOrEqual(8);
    const names = s.data.roomTags.map((t) => t.name);
    expect(names).toContain('Primary Bedroom');
    expect(names).toContain('Kitchen / Dining');
  });

  it('builds the garage with a 16-foot door and a garage room', () => {
    const s = load(builtinTemplate('garage')!.build());
    expect(s.data.openings.some((o) => o.width === 192 && o.height === 84)).toBe(true);
    expect(s.data.roomTags[0].type).toBe('garage');
    expect(s.rooms(s.data.levels.find((l) => l.kind === 'floor')!.id)).toHaveLength(1);
  });

  it('gives the metric blank plan metric wall types, sizes and spacings', () => {
    const plan = builtinTemplate('blank-metric')!.build();
    expect(plan.units).toBe('metric');
    expect(plan.settings.unitDisplay).toEqual({ units: 'mm', fraction: 8, decimals: null });
    expect(mm(plan.settings.ceilingHeight)).toBe(2400);
    expect(mm(plan.settings.door.width)).toBe(900);
    expect(mm(plan.settings.door.height)).toBe(2100);
    expect(mm(plan.settings.window.sill)).toBe(900);
    expect(mm(plan.levels[0].height)).toBe(2400);
    expect(plan.settings.door).toEqual(METRIC_SETTINGS.door);
    expect(plan.walls).toHaveLength(0);
    expect(mm(plan.settings.studSpacing!)).toBe(600);
    expect(mm(plan.settings.joistSpacing!)).toBe(450);
    expect(mm(plan.settings.stairs!.width)).toBe(900);
    // After loading, the wall-type defaults decide the thicknesses: 200 mm and 100 mm, not 2x6 / 2x4 walls.
    const s = load(plan);
    expect(s.data.settings.exteriorWallType).toBe(METRIC_EXTERIOR);
    expect(s.data.settings.interiorWallType).toBe(METRIC_INTERIOR);
    expect(mm(s.data.settings.exteriorWallThickness)).toBe(200);
    expect(mm(s.data.settings.interiorWallThickness)).toBe(100);
    expect(s.data.wallTypes!.some((t) => /siding-6|interior-4/i.test(t.id))).toBe(false);
  });

  it('defines metric wall types that add up to their names', () => {
    for (const t of metricWallTypes()) {
      const total = mm(t.layers.reduce((a, l) => a + l.thickness, 0));
      const n = /-(\d+)/.exec(t.name)?.[1];
      if (n) expect(total).toBe(Number(n));
      expect(t.main).toBeGreaterThanOrEqual(0);
      expect(t.main).toBeLessThan(t.layers.length);
    }
    const ext = metricWallTypes().find((t) => t.id === METRIC_EXTERIOR)!;
    const framing = ext.layers.find((l) => l.role === 'framing')!;
    expect(mm(framing.thickness)).toBe(140);
    expect(mm(framing.spacing!)).toBe(600);
  });

  it('uses the sample house for the ranch starter', () => {
    const ranch = builtinTemplate('ranch')!.build();
    const sample = samplePlan();
    expect(ranch.walls.length).toBe(sample.walls.length);
    expect(ranch.roomTags.map((t) => t.name)).toEqual(sample.roomTags.map((t) => t.name));
    expect(ranch.levels[0].height).toBe(PLATE_8);
  });
});

describe('plan units', () => {
  it('normalizes the display format', () => {
    expect(normalizeDisplay(undefined, 'imperial')).toEqual(defaultDisplay('imperial'));
    expect(normalizeDisplay({ units: 'cm', decimals: 2.4 }, 'metric')).toEqual({ units: 'cm', fraction: 8, decimals: 2 });
    expect(normalizeDisplay({ units: 'yards', fraction: 3 }, 'metric')).toEqual({ units: 'mm', fraction: 8, decimals: null });
  });

  it('gives older plans units: the display they have, else the New Plans system', () => {
    const d = emptyPlan();
    expect(inferUnits(d, 'metric')).toBe('metric');
    d.settings.unitDisplay = { units: 'ft-in', fraction: 16, decimals: null };
    expect(inferUnits(d, 'metric')).toBe('imperial');
    // A plan without a display keeps the units shown until now, if they are of its system.
    const old = emptyPlan();
    migrateUnits(old, 'imperial', { units: 'in', fraction: 4 });
    expect(old.units).toBe('imperial');
    expect(old.settings.unitDisplay).toEqual({ units: 'in', fraction: 4, decimals: null });
    const other = emptyPlan();
    migrateUnits(other, 'imperial', { units: 'mm', fraction: 8 });
    expect(other.settings.unitDisplay!.units).toBe('ft-in');
  });

  it('formats metric lengths to the plan’s decimal places (core/units.ts)', () => {
    try {
      setUnitSystem('mm');
      expect(formatLength(100)).toBe('2540 mm');
      setMetricDecimals(1);
      expect(formatLength(1)).toBe('25.4 mm');
      setUnitSystem('m');
      setMetricDecimals(2);
      expect(formatLength(100)).toBe('2.54 m');
      setMetricDecimals(null);
      expect(formatLength(100)).toBe('2.54 m');
      expect(formatLength(1)).toBe('0.025 m');
    } finally {
      setMetricDecimals(null);
      setUnitSystem('ft-in', 8);
    }
  });

  it('keeps a plan’s units and display through a save and load', () => {
    const s = load(builtinTemplate('blank-metric')!.build());
    expect(s.data.units).toBe('metric');
    s.commit((d) => (d.settings.unitDisplay = { units: 'm', fraction: 8, decimals: 2 }));
    const again = load(JSON.parse(JSON.stringify(s.data)));
    expect(again.data.units).toBe('metric');
    expect(again.data.settings.unitDisplay).toEqual({ units: 'm', fraction: 8, decimals: 2 });
  });
});

describe('My Defaults', () => {
  it('saves, loads and forgets one set per unit system', () => {
    const store = memoryStore();
    expect(loadMyDefaults('imperial', store)).toBeNull();
    const plan = emptyPlan();
    plan.units = 'imperial';
    plan.settings.exteriorWallThickness = 8;
    (plan.settings as unknown as Record<string, unknown>).roofPitch = 7; // a feature-added setting
    plan.wallTypes = [{ id: 't1', name: 'Brick', layers: [{ name: 'Brick', thickness: 4, material: 'brick-red', role: 'cladding' }], main: 0 }];
    saveMyDefaults(plan, store, new Date('2026-10-01T00:00:00Z'));
    const metric = builtinTemplate('blank-metric')!.build();
    saveMyDefaults(metric, store, new Date('2026-10-02T00:00:00Z'));
    const mine = loadMyDefaults('imperial', store)!;
    expect(mine.saved).toBe('2026-10-01T00:00:00.000Z');
    expect(mine.units).toBe('imperial');
    expect(mine.settings.exteriorWallThickness).toBe(8);
    expect((mine.settings as unknown as Record<string, unknown>).roofPitch).toBe(7);
    expect(mine.wallTypes).toHaveLength(1);
    expect(loadMyDefaults('metric', store)!.saved).toBe('2026-10-02T00:00:00.000Z');
    forgetMyDefaults('imperial', store);
    expect(loadMyDefaults('imperial', store)).toBeNull();
    expect(loadMyDefaults('metric', store)).not.toBeNull();
    forgetMyDefaults('metric', store);
    expect(store.data.size).toBe(0);
  });

  it('reads the single set older versions saved', () => {
    const store = memoryStore();
    store.setItem('house-designer:my-defaults', JSON.stringify({ settings: { ...emptyPlan().settings, ceilingHeight: 100 }, saved: '2026-01-01T00:00:00Z' }));
    expect(loadMyDefaults('imperial', store)!.settings.ceilingHeight).toBe(100);
    expect(loadMyDefaults('metric', store)).toBeNull();
  });

  it('applies to new plans: settings, wall types and empty floors', () => {
    const plan = emptyPlan();
    plan.wallTypes = [{ id: 'keep', name: 'Keep', layers: [], main: 0 }];
    applyDefaults(plan, {
      settings: { ...emptyPlan().settings, ceilingHeight: 108, floorThickness: 14, door: { width: 32, height: 80 }, roofPitch: 6 } as never,
      wallTypes: [{ id: 'mine', name: 'Mine', layers: [], main: 0 }],
    });
    expect(plan.settings.ceilingHeight).toBe(108);
    expect(plan.settings.door).toEqual({ width: 32, height: 80 });
    expect((plan.settings as unknown as Record<string, unknown>).roofPitch).toBe(6);
    expect(plan.levels[0].height).toBe(108);
    expect(plan.levels[0].floorThickness).toBe(14);
    expect(plan.wallTypes!.map((t) => t.id)).toEqual(['keep', 'mine']);
    // A drawn template keeps its floor heights.
    const ranch = samplePlan();
    const h = ranch.levels[0].height;
    applyDefaults(ranch, { settings: { ...ranch.settings, ceilingHeight: 120 } });
    expect(ranch.levels[0].height).toBe(h);
    expect(ranch.settings.ceilingHeight).toBe(120);
    expect(() => load(ranch)).not.toThrow();
  });

  it('merges nested settings deeply and replaces arrays', () => {
    const base = { a: 1, door: { width: 36, height: 80 }, list: [1, 2], keep: 'x' };
    const out = deepMerge(base, { door: { width: 30 }, list: [3], extra: { y: 1 } });
    expect(out).toEqual({ a: 1, door: { width: 30, height: 80 }, list: [3], keep: 'x', extra: { y: 1 } });
    expect(base.door.width).toBe(36);
  });
});

describe('user templates', () => {
  it('purges the drawing but keeps the defaults and units', () => {
    const plan = samplePlan() as PlanData & { ifcProjectId?: string };
    plan.ifcProjectId = 'abc';
    plan.units = 'imperial';
    plan.settings.interiorWallThickness = 3.5;
    plan.materials = { ground: 'gravel', [`${plan.walls[0].id}:left`]: 'brick-red' };
    plan.wallTypes = [{ id: 'w', name: 'W', layers: [], main: 0 }];
    plan.layerSets.push({ id: 'elec', name: 'Electrical Plan', overrides: { furniture: false } });
    const t = templateFromPlan(plan, false);
    expect(t.walls).toHaveLength(0);
    expect(t.openings).toHaveLength(0);
    expect(t.roomTags).toHaveLength(0);
    expect(t.levels).toHaveLength(1);
    expect(t.units).toBe('imperial');
    expect(t.settings.interiorWallThickness).toBe(3.5);
    expect(t.materials).toEqual({ ground: 'gravel' });
    expect(t.wallTypes).toHaveLength(1);
    expect(t.layerSets.map((s) => s.name)).toContain('Electrical Plan');
    expect((t as { ifcProjectId?: string }).ifcProjectId).toBeUndefined();
    expect(() => load(t)).not.toThrow();
  });

  it('keeps templates in the library (IndexedDB or another store) and moves old localStorage ones', async () => {
    const legacy = memoryStore();
    const old: UserTemplate = { id: 'user:old', name: 'Old', description: '', created: '2026-01-01T00:00:00Z', units: 'imperial', plan: templateFromPlan(samplePlan(), true) };
    legacy.setItem(TEMPLATES_KEY, JSON.stringify([old]));
    const kv = memoryAsyncStore();
    const lib = new TemplateLibrary(async () => kv, legacy);
    let changes = 0;
    lib.onChange(() => changes++);
    await lib.ready();
    expect(lib.all().map((t) => t.id)).toEqual(['user:old']);
    expect(legacy.getItem(TEMPLATES_KEY)).toBeNull();
    expect(JSON.parse(kv.data.get('templates')!)).toHaveLength(1);
    const t: UserTemplate = { id: 'user:1', name: 'Mine', description: 'With walls', created: '2026-10-01T00:00:00Z', units: 'metric', plan: templateFromPlan(samplePlan(), true) };
    await lib.put(t);
    await lib.update('user:1', (x) => (x.name = 'Renamed'));
    expect(lib.get('user:1')!.name).toBe('Renamed');
    await lib.remove('user:old');
    expect(lib.all().map((x) => x.name)).toEqual(['Renamed']);
    expect(changes).toBeGreaterThanOrEqual(4);
    // A fresh library reads them back.
    const again = new TemplateLibrary(async () => kv, memoryStore());
    await again.ready();
    expect(again.all().map((x) => x.id)).toEqual(['user:1']);
    const fresh = planFromTemplate(again.all()[0]);
    expect(fresh.units).toBe('metric');
    const s = load(fresh);
    expect(s.rooms(s.data.levels.find((l) => l.kind === 'floor')!.id).length).toBe(6);
  });

  it('leaves the list unchanged when the store refuses a write', async () => {
    const kv = memoryAsyncStore();
    const lib = new TemplateLibrary(async () => kv, null);
    await lib.ready();
    kv.set = async () => {
      throw new Error('QuotaExceededError');
    };
    const t: UserTemplate = { id: 'user:x', name: 'X', description: '', created: '', units: 'imperial', plan: emptyPlan() };
    await expect(lib.put(t)).rejects.toThrow('Quota');
    expect(lib.all()).toHaveLength(0);
  });

  it('exports templates as .house plan files and imports them again', () => {
    const t: UserTemplate = { id: 'user:9', name: 'Metric Starter', description: 'Mine', created: '2026-10-01T00:00:00.000Z', units: 'metric', plan: builtinTemplate('blank-metric')!.build() };
    const text = templateFileText(t);
    expect(templateFileName('A/B: C?')).toBe('A-B- C-.house');
    // The file is an ordinary plan.
    expect(() => load(JSON.parse(text))).not.toThrow();
    const back = parseTemplateFile(text, 'whatever.house', new Date('2026-10-05T00:00:00Z'));
    expect(back.name).toBe('Metric Starter');
    expect(back.description).toBe('Mine');
    expect(back.units).toBe('metric');
    expect(back.kind).toBe('template');
    expect(back.id).not.toBe('user:9');
    expect((back.plan as unknown as Record<string, unknown>).templateInfo).toBeUndefined();
    // A plain plan file becomes a template named after the file.
    const plain = parseTemplateFile(JSON.stringify(samplePlan()), 'C:\\plans\\Lake House.house');
    expect(plain.name).toBe('Lake House');
    expect(plain.units).toBe('imperial');
    expect(() => parseTemplateFile('{"hello":1}', 'x.house')).toThrow();
    expect(() => parseTemplateFile('not json', 'x.house')).toThrow(/not an Open 3D House Designer/);
  });
});

describe('Reset to Defaults', () => {
  function roomsOf(s: PlanStore): RoomInfo[] {
    return s.data.levels.flatMap((l) => s.rooms(l.id).map((r) => ({ levelId: r.levelId, wallIds: r.wallIds, tagId: r.tag?.id })));
  }

  it('puts room ceiling heights, wall heights, roof directives and dimension text back', () => {
    const s = load(builtinTemplate('ranch')!.build());
    const L = s.data.levels.find((l) => l.kind === 'floor')!;
    const great = s.rooms(L.id).find((r) => r.tag?.name === 'Great Room')!;
    s.commit((d) => {
      const tag = d.roomTags.find((t) => t.id === great.tag!.id) as PlanData['roomTags'][number] & { ceiling?: { type: string; height?: number } };
      tag.ceiling = { type: 'flat', height: 120 };
      for (const id of great.wallIds) d.walls.find((w) => w.id === id)!.height = 120;
      const other = d.walls.find((w) => !great.wallIds.includes(w.id))!;
      other.height = 90;
      (other as unknown as { roof?: unknown }).roof = { gable: true };
      (d as unknown as { dimensions: unknown[] }).dimensions = [{ id: 'd1', textOverride: 'TYP.' }, { id: 'd2' }];
    });
    // Wall heights alone: a wall around a room that keeps its own ceiling stays at that ceiling.
    let counts = resetToDefaults(s.data, roomsOf(s), [L.id], { heights: false, roofDirectives: false, wallHeights: true, dimensionText: false });
    expect(counts.walls).toBe(1);
    for (const id of great.wallIds) expect(s.wall(id)!.height).toBe(120);
    // Room heights: the room follows its floor and its walls come back down.
    counts = resetToDefaults(s.data, roomsOf(s), [L.id], { heights: true, roofDirectives: true, wallHeights: false, dimensionText: true });
    expect(counts.rooms).toBe(1);
    // Each wall once: a wall kept whole where others tee into it bounds the room along several edges.
    expect(great.wallIds.length).toBeGreaterThan(new Set(great.wallIds).size);
    expect(counts.walls).toBe(new Set(great.wallIds).size);
    expect(counts.roofWalls).toBe(1);
    expect(counts.dimensions).toBe(1);
    for (const id of great.wallIds) expect(s.wall(id)!.height).toBe(L.height);
    expect((s.data.roomTags.find((t) => t.id === great.tag!.id) as { ceiling?: unknown }).ceiling).toBeUndefined();
    expect(s.data.walls.some((w) => (w as unknown as { roof?: unknown }).roof)).toBe(false);
    expect(describeReset(counts)).toMatch(/1 room \(heights\), \d+ walls \(heights\), 1 wall \(roof directives\) and 1 dimension/);
    expect(describeReset({ rooms: 0, walls: 0, roofWalls: 0, dimensions: 0 })).toBeNull();
  });

  it('only touches the floors in scope', () => {
    const s = load(builtinTemplate('two-story')!.build());
    const [f1, f2] = s.data.levels.filter((l) => l.kind === 'floor');
    s.commit((d) => {
      for (const w of d.walls) w.height = 50;
    });
    const c = resetToDefaults(s.data, roomsOf(s), [f2.id], { heights: false, roofDirectives: false, wallHeights: true, dimensionText: false });
    expect(c.walls).toBe(s.data.walls.filter((w) => w.levelId === f2.id).length);
    expect(s.data.walls.filter((w) => w.levelId === f1.id).every((w) => w.height === 50)).toBe(true);
    expect(s.data.walls.filter((w) => w.levelId === f2.id).every((w) => w.height === f2.height)).toBe(true);
  });
});

describe('thumbnails and card statistics', () => {
  it('draws walls, rooms and window panes for a plan', () => {
    const svg = planThumbnail(samplePlan(), 168, 104);
    expect(svg.startsWith('<svg')).toBe(true);
    expect(svg).toContain('fill="#34322d"');
    expect(svg).toContain('fill="#a9d4ef"');
    expect(svg).not.toContain('NaN');
    expect(planThumbnail(emptyPlan(), 168, 104, 'Metric')).toContain('>Metric<');
  });

  it('draws Floor 1 only (not the foundation or upper floors beside it)', () => {
    const one = planThumbnail(builtinTemplate('two-story')!.build());
    const plan = builtinTemplate('two-story')!.build();
    // Without Floor 2 the picture is the same.
    const f2 = plan.levels.find((l) => l.name === 'Floor 2')!.id;
    plan.walls = plan.walls.filter((w) => w.levelId !== f2);
    plan.roomTags = plan.roomTags.filter((t) => t.levelId !== f2);
    const ids = new Set(plan.walls.map((w) => w.id));
    plan.openings = plan.openings.filter((o) => ids.has(o.wallId));
    expect(planThumbnail(plan)).toBe(one);
  });

  it('counts living floors and living area, not the foundation', () => {
    const ranch = planStats(builtinTemplate('ranch')!.build());
    expect(ranch.floors).toBe(1);
    // 44' x 32' measured to the outside of the walls.
    expect(Math.round(ranch.living / 144)).toBeGreaterThan(1300);
    expect(Math.round(ranch.living / 144)).toBeLessThan(1500);
    const two = planStats(builtinTemplate('two-story')!.build());
    expect(two.floors).toBe(2);
    expect(Math.round(two.living / 144)).toBeGreaterThan(1900);
    const cottage = planStats(builtinTemplate('cottage')!.build());
    expect(Math.round(cottage.living / 144)).toBeGreaterThan(450);
    expect(Math.round(cottage.living / 144)).toBeLessThan(520);
    const garage = planStats(builtinTemplate('garage')!.build());
    expect(garage.living).toBe(0);
    expect(Math.round(garage.garage / 144)).toBeGreaterThan(550);
    expect(Math.round(garage.garage / 144)).toBeLessThan(620);
    expect(planStats(emptyPlan()).floors).toBe(0);
  });

  it('includes the site: terrain, property lines, paving and fences', () => {
    const plan = samplePlan();
    const site = plan as unknown as Record<string, unknown>;
    site.terrain = { perimeter: [{ x: -600, y: -600 }, { x: 1200, y: -600 }, { x: 1200, y: 1000 }, { x: -600, y: 1000 }] };
    site.propertyLines = [{ id: 'p', pts: [{ x: -500, y: -500 }, { x: 1100, y: -500 }, { x: 1100, y: 900 }], closed: false }];
    site.paved = [{ id: 'dr', kind: 'driveway', shape: 'line', pts: [{ x: 200, y: 400 }, { x: 200, y: 900 }], width: 144 }];
    site.fences = [{ id: 'f', pts: [{ x: -550, y: 950 }, { x: 1150, y: 950 }], style: 'privacy', height: 72, postSpacing: 96 }];
    const svg = planThumbnail(plan);
    expect(svg).toContain('#e6efdc'); // terrain
    expect(svg).toContain('#b0503c'); // property line
    expect(svg).toContain('#d9d6cf'); // driveway
    expect(svg).toContain('#8a7a62'); // fence
    expect(svg).not.toContain('NaN');
  });
});
