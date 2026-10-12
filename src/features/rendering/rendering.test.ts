import { describe, expect, it } from 'vitest';
import { PlanStore, emptyPlan, samplePlan } from '../../core/model';
import * as THREE from 'three';
import { CITIES, cityAt } from './cities';
import { featureEdges } from './edges';
import { airMass, daylightFor, sunlightColor } from './lighting';
import { DEFAULT_RENDER, defaultSun, renderOf, sanitizeRender, sanitizeSun, sunOf } from './settings';
import { isDstInEffect, solarPosition } from './solar';
import { StudyPlayer, dayIndex, hourlyTimes, studyAt, studyRange, studyStep, type StudyConfig } from './study';
import { techniqueTraits } from './techniques';

describe('daylight model', () => {
  it('is bright and nearly white at noon, dark at night', () => {
    const noon = daylightFor(180, 70);
    const night = daylightFor(0, -30);
    expect(noon.daylight).toBe(1);
    expect(noon.moon).toBe(false);
    expect(noon.keyIntensity).toBeGreaterThan(2);
    expect(Math.min(...noon.keyColor)).toBeGreaterThan(0.75);
    expect(night.daylight).toBe(0);
    expect(night.moon).toBe(true);
    expect(night.keyIntensity).toBeLessThan(0.5);
    expect(night.hemiIntensity).toBeLessThan(noon.hemiIntensity / 3);
  });

  it('turns the sun orange near the horizon', () => {
    const low = sunlightColor(3).color;
    expect(low[0]).toBeCloseTo(1, 5);
    expect(low[2]).toBeLessThan(0.35);
    expect(airMass(90)).toBeCloseTo(1, 2);
    expect(airMass(0)).toBeGreaterThan(30);
  });

  it('dims the sun monotonically as it sets', () => {
    let prev = Infinity;
    for (const e of [60, 30, 15, 8, 4, 1, -1, -3]) {
      const i = daylightFor(200, e).keyIntensity;
      if (!daylightFor(200, e).moon) {
        expect(i).toBeLessThanOrEqual(prev + 1e-9);
        prev = i;
      }
    }
  });

  it('puts the moon in the opposite sky at night', () => {
    const d = daylightFor(250, -20);
    expect(d.keyAzimuth).toBeCloseTo(70, 6);
    expect(d.keyElevation).toBeGreaterThan(20);
  });
});

describe('sun and render settings in the plan', () => {
  it('fills sun defaults on load (Kansas City for the default location)', () => {
    const store = new PlanStore();
    store.load(emptyPlan());
    const sun = store.data.settings.sun!;
    expect(sun.city).toBe('Kansas City, MO');
    expect(sun.utcOffset).toBe(-6);
    expect(sun.dst).toBe(true);
    expect(sun.auto).toBe(true);
    expect(sun.minutes).toBe(14 * 60);
    expect(sun.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  it('repairs bad sun data and keeps good data through save/load', () => {
    const plan = samplePlan();
    plan.settings.sun = { date: '2026-02-31', minutes: 5000, utcOffset: Number.NaN, dst: true, auto: true };
    (plan as unknown as { rendering: unknown }).rendering = { technique: 'nope', exposure: 2, sky: false };
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(plan)));
    const sun = store.data.settings.sun!;
    expect(sun.minutes).toBe(1439);
    expect(sun.date).not.toBe('2026-02-31');
    expect(Number.isFinite(sun.utcOffset)).toBe(true);
    const r = renderOf(store.data);
    expect(r.technique).toBe('standard');
    expect(r.exposure).toBe(2);
    expect(r.sky).toBe(false);
    store.commit((d) => (d.settings.sun = { ...sunOf(d), date: '2026-06-21', minutes: 600 }));
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.settings.sun).toMatchObject({ date: '2026-06-21', minutes: 600 });
  });

  it('sun edits are undoable, rendering settings are not part of history', () => {
    const store = new PlanStore();
    store.load(samplePlan());
    const before = store.data.settings.sun!.minutes;
    store.commit((d) => (d.settings.sun = { ...sunOf(d), minutes: before + 60 }));
    store.mutateWithoutHistory((d) => (d.rendering = { ...DEFAULT_RENDER, technique: 'clay' }));
    store.undo();
    expect(store.data.settings.sun!.minutes).toBe(before);
    expect(renderOf(store.data).technique).toBe('clay');
  });

  it('sanitizes values', () => {
    expect(sanitizeSun({ utcOffset: 5.6 }, 0, 77).utcOffset).toBe(5.5);
    expect(sanitizeSun(undefined, 51.51, -0.13).city).toBe('London');
    expect(defaultSun(0, 100).utcOffset).toBe(7);
    const r = sanitizeRender({ glassColor: 'red', ptBounces: 99, clouds: -1 });
    expect(r.glassColor).toBe(DEFAULT_RENDER.glassColor);
    expect(r.ptBounces).toBe(20);
    expect(r.clouds).toBe(0);
  });
});

describe('city presets', () => {
  it('has about forty cities with sane data', () => {
    expect(CITIES.length).toBeGreaterThanOrEqual(40);
    for (const c of CITIES) {
      expect(Math.abs(c.latitude)).toBeLessThanOrEqual(90);
      expect(Math.abs(c.longitude)).toBeLessThanOrEqual(180);
      // A city's zone is within a few hours of its solar longitude.
      expect(Math.abs(c.utcOffset - c.longitude / 15)).toBeLessThan(3.5);
    }
    expect(new Set(CITIES.map((c) => c.name)).size).toBe(CITIES.length);
    expect(cityAt(39.1, -94.6)?.name).toBe('Kansas City, MO');
  });

  it('gives noon sun high in summer and DST where observed', () => {
    for (const c of CITIES) {
      const summer = c.latitude >= 0 ? '2026-06-21' : '2026-12-21';
      const decl = c.latitude >= 0 ? 23.44 : -23.44;
      const noon = 12 * 60 + (c.longitude - c.utcOffset * 15) * -4;
      const p = solarPosition({ latitude: c.latitude, longitude: c.longitude, date: summer, minutes: noon, utcOffset: c.utcOffset });
      expect(Math.abs(p.elevation - (90 - Math.abs(c.latitude - decl)))).toBeLessThan(1);
      if (c.dst) expect(isDstInEffect(summer, c.latitude, c.longitude)).toBe(true);
    }
  });
});

describe('sun studies', () => {
  const loc = { latitude: 39.74, longitude: -104.99 };
  const sun = { utcOffset: -7, dst: true };
  const day: StudyConfig = { mode: 'day', date: '2026-06-21', minutes: 600, speed: 60, loop: false };

  it('runs from just before sunrise to just after sunset', () => {
    const r = studyRange(day, sun, loc);
    expect(r.start).toBeGreaterThan(4 * 60 + 50);
    expect(r.start).toBeLessThan(5 * 60 + 32);
    expect(r.end).toBeGreaterThan(20 * 60 + 31);
    expect(r.end).toBeLessThan(21 * 60);
  });

  it('steps, ends and loops', () => {
    const r = studyRange(day, sun, loc);
    expect(studyStep(day, r, r.start, 1).t).toBeCloseTo(r.start + 60, 6);
    expect(studyStep(day, r, r.end - 10, 1)).toEqual({ t: r.end, ended: true });
    const looped = studyStep({ ...day, loop: true }, r, r.end - 10, 1);
    expect(looped.ended).toBe(false);
    expect(looped.t).toBeCloseTo(r.start + 50, 6);
  });

  it('a year study keeps the time and walks the dates', () => {
    const year: StudyConfig = { mode: 'year', date: '2026-03-01', minutes: 15 * 60, speed: 30, loop: true };
    expect(studyRange(year, sun, loc)).toEqual({ start: 0, end: 364 });
    expect(studyAt(year, 0)).toEqual({ date: '2026-01-01', minutes: 900 });
    expect(studyAt(year, 171.5).date).toBe('2026-06-21');
    expect(dayIndex('2026-03-01')).toBe(59);
  });

  it('the player drives the sun override and stops cleanly', () => {
    const frames: ({ date: string; minutes: number } | null)[] = [];
    const p = new StudyPlayer(
      { ...day },
      () => ({ date: day.date, minutes: 600, utcOffset: -7, dst: true, auto: true }),
      () => loc,
      (f) => frames.push(f),
      () => {},
    );
    p.play();
    p.tick(2);
    expect(p.frame().minutes).toBeCloseTo(p.span.start + 120, 6);
    p.stop();
    expect(frames[frames.length - 1]).toBeNull();
  });

  it('lists whole hours of daylight for image sheets', () => {
    const hours = hourlyTimes({ date: '2026-06-21', utcOffset: -7, dst: true }, loc);
    expect(hours[0]).toBe(6 * 60);
    expect(hours[hours.length - 1]).toBe(20 * 60);
  });
});

describe('feature edges', () => {
  /** Triangles of an axis-aligned box from (x0,y0,z0) to (x1,y1,z1), outward winding. */
  function box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): number[] {
    const g = new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0).toNonIndexed();
    g.translate((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
    return Array.from(g.getAttribute('position').array as Float32Array);
  }
  const count = (segs: number[]): number => segs.length / 6;

  it('draws the 12 edges of a box and no diagonals', () => {
    expect(count(featureEdges(box(0, 0, 0, 10, 10, 10)))).toBe(12);
  });

  it('hides the seam between two wall pieces that meet end to end', () => {
    const one = featureEdges([...box(0, 0, 0, 10, 8, 1), ...box(10, 0, 0, 20, 8, 1)]);
    // Exactly the outline of one 20-long box: the shared end caps cancel and leave no seam.
    expect(count(one)).toBe(12);
    const xs = new Set<number>();
    for (let i = 0; i < one.length; i += 6) if (one[i] === one[i + 3]) xs.add(one[i]);
    expect(xs.has(10)).toBe(false);
  });

  it('opens a window: jambs are drawn only beside the opening', () => {
    // A wall 0..30 with a window gap 10..20 between heights 3 and 7: left and right
    // full-height pieces plus pieces below and above the gap.
    const segs = featureEdges([...box(0, 0, 0, 10, 10, 1), ...box(20, 0, 0, 30, 10, 1), ...box(10, 0, 0, 20, 3, 1), ...box(10, 7, 0, 20, 10, 1)]);
    for (let i = 0; i < segs.length; i += 6) {
      const vertical = segs[i] === segs[i + 3] && segs[i + 2] === segs[i + 5];
      if (vertical && (segs[i] === 10 || segs[i] === 20)) {
        expect(Math.min(segs[i + 1], segs[i + 4])).toBeCloseTo(3, 5);
        expect(Math.max(segs[i + 1], segs[i + 4])).toBeCloseTo(7, 5);
      }
    }
  });

  it('keeps a real corner between two boxes', () => {
    // An L: the second box sits on the end of the first, set back.
    const segs = featureEdges([...box(0, 0, 0, 10, 8, 1), ...box(9, 0, 1, 10, 8, 10)]);
    expect(count(segs)).toBeGreaterThan(12);
  });
});

describe('techniques', () => {
  it('describes each technique', () => {
    expect(techniqueTraits('standard').swap).toBe(false);
    expect(techniqueTraits('clay').ao).toBe(true);
    // Vector View: shadows (at its Shadow Intensity) like Chief, flat colours, white background.
    expect(techniqueTraits('lines')).toMatchObject({ edges: true, shadows: true, flat: true, background: '#ffffff' });
    expect(techniqueTraits('handdrawn')).toMatchObject({ edges: true, sketch: true, shadows: false });
    expect(techniqueTraits('duotone').swap).toBe(false);
    expect(techniqueTraits('clay').ambient).toBeLessThan(1);
    expect(techniqueTraits('technical').edges).toBe(true);
    expect(techniqueTraits('glass').shadows).toBe(false);
  });
});

describe('3D view option commands', () => {
  it('keeps the rendering feature\'s Toggle Shadows and Hide Camera-Facing Exterior Walls after the camera navigation re-registers', async () => {
    const reg = await import('../../core/registry');
    await import('../../core/view3d-nav');
    await import('./index');
    // Features start: camera navigation registers its per-tab commands again.
    reg.features.get('core.camera-navigation')!.init!({} as never);
    expect(reg.commands.get('view3d.shadows')!.menu).toBe('3D/Rendering');
    expect(reg.commands.get('view3d.hideFacingWalls')!.menu).toBe('3D/Rendering');
    expect(reg.commands.get('view3d.orbit')!.menu).toBe('3D/Move Camera With Mouse');
  });
});
