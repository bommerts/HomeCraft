// Built-in templates, user templates, My Defaults and thumbnails (no DOM).

import { describe, expect, it } from 'vitest';
import { PlanStore, emptyPlan, samplePlan, type PlanData } from '../../core/model';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import { BUILTIN_TEMPLATES, METRIC_SETTINGS, builtinTemplate } from './builtins';
import {
  applyDefaults,
  deepMerge,
  forgetMyDefaults,
  loadMyDefaults,
  loadUserTemplates,
  planFromTemplate,
  saveMyDefaults,
  saveUserTemplates,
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

describe('built-in templates', () => {
  it('has the expected templates', () => {
    expect(BUILTIN_TEMPLATES.map((t) => t.id)).toEqual(['blank', 'blank-metric', 'ranch', 'two-story', 'cottage', 'garage']);
    expect(builtinTemplate('blank-metric')?.offerUnits).toBe(true);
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

  it('builds a two-story house with rooms on both floors', () => {
    const s = load(builtinTemplate('two-story')!.build());
    expect(s.data.levels).toHaveLength(2);
    expect(s.data.levels[1].elevation).toBe(s.data.levels[0].height + s.data.levels[1].floorThickness);
    for (const l of s.data.levels) {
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
    expect(s.rooms(s.data.levels[0].id)).toHaveLength(1);
  });

  it('gives the metric blank plan metric-friendly defaults', () => {
    const plan = builtinTemplate('blank-metric')!.build();
    const mm = (inches: number): number => Math.round(inches * 25.4);
    expect(mm(plan.settings.exteriorWallThickness)).toBe(200);
    expect(mm(plan.settings.interiorWallThickness)).toBe(100);
    expect(mm(plan.settings.ceilingHeight)).toBe(2400);
    expect(mm(plan.settings.door.width)).toBe(900);
    expect(mm(plan.settings.door.height)).toBe(2100);
    expect(mm(plan.settings.window.sill)).toBe(900);
    expect(mm(plan.levels[0].height)).toBe(2400);
    expect(plan.settings.door).toEqual(METRIC_SETTINGS.door);
    expect(plan.walls).toHaveLength(0);
  });

  it('uses the sample house for the ranch starter', () => {
    const ranch = builtinTemplate('ranch')!.build();
    const sample = samplePlan();
    expect(ranch.walls.length).toBe(sample.walls.length);
    expect(ranch.roomTags.map((t) => t.name)).toEqual(sample.roomTags.map((t) => t.name));
  });
});

describe('My Defaults', () => {
  it('saves, loads and forgets', () => {
    const store = memoryStore();
    expect(loadMyDefaults(store)).toBeNull();
    const plan = emptyPlan();
    plan.settings.exteriorWallThickness = 8;
    (plan.settings as unknown as Record<string, unknown>).roofPitch = 7; // a feature-added setting
    plan.wallTypes = [{ id: 't1', name: 'Brick', layers: [{ name: 'Brick', thickness: 4, material: 'brick-red', role: 'cladding' }], main: 0 }];
    saveMyDefaults(plan, store, new Date('2026-10-01T00:00:00Z'));
    const mine = loadMyDefaults(store)!;
    expect(mine.saved).toBe('2026-10-01T00:00:00.000Z');
    expect(mine.settings.exteriorWallThickness).toBe(8);
    expect((mine.settings as unknown as Record<string, unknown>).roofPitch).toBe(7);
    expect(mine.wallTypes).toHaveLength(1);
    forgetMyDefaults(store);
    expect(loadMyDefaults(store)).toBeNull();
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
  it('purges the drawing but keeps the defaults', () => {
    const plan = samplePlan() as PlanData & { ifcProjectId?: string };
    plan.ifcProjectId = 'abc';
    plan.settings.interiorWallThickness = 3.5;
    plan.materials = { ground: 'gravel', [`${plan.walls[0].id}:left`]: 'brick-red' };
    plan.wallTypes = [{ id: 'w', name: 'W', layers: [], main: 0 }];
    plan.layerSets.push({ id: 'elec', name: 'Electrical Plan', overrides: { furniture: false } });
    const t = templateFromPlan(plan, false);
    expect(t.walls).toHaveLength(0);
    expect(t.openings).toHaveLength(0);
    expect(t.roomTags).toHaveLength(0);
    expect(t.levels).toHaveLength(1);
    expect(t.settings.interiorWallThickness).toBe(3.5);
    expect(t.materials).toEqual({ ground: 'gravel' });
    expect(t.wallTypes).toHaveLength(1);
    expect(t.layerSets.map((s) => s.name)).toContain('Electrical Plan');
    expect((t as { ifcProjectId?: string }).ifcProjectId).toBeUndefined();
    expect(() => load(t)).not.toThrow();
  });

  it('keeps the drawing when asked, and stores and reloads templates', () => {
    const store = memoryStore();
    const plan = samplePlan();
    const t: UserTemplate = { id: 'user:1', name: 'My Ranch', description: 'With walls', created: '2026-10-01T00:00:00Z', units: 'imperial', plan: templateFromPlan(plan, true) };
    saveUserTemplates([t], store);
    const list = loadUserTemplates(store);
    expect(list).toHaveLength(1);
    const fresh = planFromTemplate(list[0]);
    expect(fresh.walls).toHaveLength(plan.walls.length);
    expect(fresh).not.toBe(list[0].plan);
    const s = load(fresh);
    expect(s.rooms(s.data.levels[0].id).length).toBe(6);
    // Bad stored data is ignored.
    store.setItem('house-designer:templates', '{nope');
    expect(loadUserTemplates(store)).toEqual([]);
  });
});

describe('thumbnails', () => {
  it('draws walls, rooms and window panes for a plan', () => {
    const svg = planThumbnail(samplePlan(), 168, 104);
    expect(svg.startsWith('<svg')).toBe(true);
    expect(svg).toContain('fill="#34322d"');
    expect(svg).toContain('fill="#a9d4ef"');
    expect(svg).not.toContain('NaN');
  });

  it('draws one plan per floor and a placeholder for empty plans', () => {
    const two = planThumbnail(builtinTemplate('two-story')!.build());
    expect(two).not.toContain('NaN');
    expect(planThumbnail(emptyPlan(), 168, 104, 'Metric')).toContain('>Metric<');
    const st = planStats(builtinTemplate('two-story')!.build());
    expect(st.floors).toBe(2);
    expect(Math.round(st.area / 144)).toBeGreaterThan(1500);
  });
});
