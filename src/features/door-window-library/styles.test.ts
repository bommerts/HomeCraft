// Every library style draws its plan symbol and builds its 3D model without
// throwing, in exterior and interior walls, with arches, lites and casing
// options; and the schedules, estimator and side detection behave.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { DrawingBuilder } from '../../core/drawing';
import { addWall, emptyPlan, newId, PlanStore, samplePlan, type Opening, type PlanData } from '../../core/model';
import { features, openingStyles, schedules, type Build3DContext, type MeshMeta } from '../../core/registry';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import { openingFrame } from '../openings/index';
import './index';
import { elevationSvg } from './elevation';
import { buildCacheStats, buildOpening3d } from './model3d';
import { drawOpening2d } from './plan2d';
import { resolve, roomBeside, sideInfo, specFor } from './resolve';
import { extraSections, mainSection } from './props';
import { collectOpenings, doorHand, estimateLines, handing } from './schedules';
import { STYLE_SPECS } from './styles';

function fakeApp(data: PlanData): App {
  const store = new PlanStore();
  store.load(data);
  const prefs = new Map<string, unknown>();
  return {
    store,
    levelId: store.data.levels[0].id,
    editor: { zoom: 1 },
    prefs: { get: (k: string) => prefs.get(k), set: (k: string, v: unknown) => prefs.set(k, v) },
  } as unknown as App;
}

/** A closed 30' x 20' room: the bottom wall (y = 240) is exterior; plus an interior partition. */
function roomPlan(): { d: PlanData; ext: string; int: string } {
  const d = emptyPlan();
  const P = (x: number, y: number) => ({ x, y });
  const pts = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 108);
  addWall(d, 'L1', P(180, 0), P(180, 240), 4.5, 108);
  const ext = d.walls.find((w) => Math.abs(w.a.y - 240) < 1 && Math.abs(w.b.y - 240) < 1 && Math.min(w.a.x, w.b.x) < 100)!.id;
  const int = d.walls.find((w) => Math.abs(w.a.x - 180) < 1 && Math.abs(w.b.x - 180) < 1)!.id;
  return { d, ext, int };
}

interface Built {
  meshes: THREE.Mesh[];
  metas: MeshMeta[];
}

function fakeCtx(app: App): Build3DContext & Built {
  const mats = new Map<string, THREE.Material>();
  const out: Built = { meshes: [], metas: [] };
  return {
    ...out,
    app,
    plan: app.store.data,
    store: app.store,
    add(obj: THREE.Object3D, meta: MeshMeta) {
      obj.traverse((m) => {
        if ((m as THREE.Mesh).isMesh) {
          this.meshes.push(m as THREE.Mesh);
          this.metas.push(meta);
        }
      });
    },
    mat(surface: string | null, def: string) {
      const k = `${surface}|${def}`;
      let m = mats.get(k);
      if (!m) mats.set(k, (m = new THREE.MeshStandardMaterial({ name: def })));
      return m;
    },
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: () => 0,
    floorHoles: () => [],
    shared: new Map(),
  } as Build3DContext & Built;
}

function place(d: PlanData, wallId: string, styleId: string, extra: Partial<Opening> = {}): Opening {
  const spec = STYLE_SPECS.find((s) => s.id === styleId)!;
  const w = d.walls.find((x) => x.id === wallId)!;
  const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
  const o: Opening = { id: newId('o'), wallId, kind: spec.kind, style: styleId, offset: L / 2, ...spec.defaults, ...extra };
  d.openings.push(o);
  return o;
}

function checkMesh(m: THREE.Mesh): void {
  const pos = m.geometry.getAttribute('position');
  expect(pos.count).toBeGreaterThan(0);
  expect(pos.count % 3).toBe(0);
  expect((pos.array as Float32Array).every((v) => Number.isFinite(v))).toBe(true);
  const nor = m.geometry.getAttribute('normal');
  expect(nor.count).toBe(pos.count);
  // One painter surface key per material group.
  expect((m.userData.surfaces as unknown[]).length).toBe(m.geometry.groups.length);
}

describe('every style', () => {
  const variants: [string, Partial<Opening>][] = [
    ['default', {}],
    ['arched + lites', { arch: { type: 'elliptical', rise: 10 }, lites: 'colonial' }],
    ['craftsman casing, swing right, hinge at b', { casing: { style: 'craftsman', width: 3.5, interior: true, exterior: true, extStyle: 'brickmould', extWidth: 2 }, swingRight: true, hingeAtB: true, lites: 'diamond' }],
    ['gothic, prairie, opened', { arch: { type: 'gothic', rise: 14 }, lites: 'prairie', openAngle: 120, openPct: 60, reverseSides: true, sillTrim: 'both' }],
    [
      'Chief options: open in 3D, closed in 2D, shutters, curtains, lintel, lite grid',
      {
        showOpen3d: true,
        showOpen2d: false,
        openAngle: 40,
        openPct: 40,
        shutters: { style: 'louvered', width: 0 },
        treatment: { kind: 'curtains-valance', color: '#aabbcc' },
        lintel: { interior: true, exterior: true, width: 5, extend: 1 },
        lites: 'colonial',
        liteCols: 3,
        liteRows: 2,
        topSashOnly: true,
        thickness: 1.375,
        undercut: 1,
        swingBoth: true,
        topEdge: 'show',
        doorPanels: 'double',
        frameWidth: 2.5,
        sashWidth: 2.5,
        bottomSash: 40,
      },
    ],
    ['blinds, panel shutters, single panel', { treatment: { kind: 'blinds', color: '#ffffff' }, shutters: { style: 'panel', width: 14 }, doorPanels: 'single', showOpen3d: true, openPct: 100 }],
    ['shade, board shutters, valance', { treatment: { kind: 'shade', color: '#ffffff' }, shutters: { style: 'board', width: 0 }, swingBoth: true }],
  ];
  for (const spec of STYLE_SPECS) {
    for (const [name, extra] of variants) {
      it(`${spec.id} (${name}) draws and builds in exterior and interior walls`, () => {
        for (const wallKey of ['ext', 'int'] as const) {
          const plan = roomPlan();
          const wallId = plan[wallKey];
          const width = Math.min(spec.defaults.width, wallKey === 'int' ? 200 : 160);
          const o = place(plan.d, wallId, spec.id, { ...extra, width });
          const app = fakeApp(plan.d);
          const op = app.store.opening(o.id)!;
          const f = openingFrame(app, op)!;
          const d = new DrawingBuilder('test');
          drawOpening2d(app, d, op, f);
          expect(d.prims.length).toBeGreaterThan(0);
          for (const p of d.prims) {
            if (p.k === 'poly') for (const q of p.pts) expect(Number.isFinite(q.x) && Number.isFinite(q.y)).toBe(true);
            if (p.k === 'arc') expect(Number.isFinite(p.a0) && Number.isFinite(p.a1) && p.r > 0).toBe(true);
          }
          const ctx = fakeCtx(app);
          buildOpening3d(ctx, op, f);
          // A plain drywall-wrapped opening adds nothing: the wall's own cut faces are its returns.
          if (!(spec.family === 'wrapped' && !extra.arch && !extra.casing)) expect(ctx.meshes.length).toBeGreaterThan(0);
          let tris = 0;
          for (const m of ctx.meshes) {
            checkMesh(m);
            tris += m.geometry.getAttribute('position').count / 3;
          }
          // Keep models light: a big garage door or bow window stays well under this.
          expect(tris).toBeLessThan(30000);
          // Meshes belong to the opening (or its wall, for arch fills).
          for (const meta of ctx.metas) expect(['opening', 'wall']).toContain(meta.ref?.type);
          expect(elevationSvg(spec, op)).toContain('<svg');
        }
      });
    }
  }
});

describe('window treatments', () => {
  it('builds the simple Treatment unless the window has Curtains or Blinds of its own', () => {
    const treated = (own?: Record<string, string>): number => {
      const plan = roomPlan();
      place(plan.d, plan.ext, 'double-hung', { treatment: { kind: 'curtains', color: '#aabbcc' }, ...(own ? { treatments: own } : {}) } as Partial<Opening>);
      const app = fakeApp(plan.d);
      const op = app.store.data.openings[0];
      const ctx = fakeCtx(app);
      buildOpening3d(ctx, op, openingFrame(app, op)!);
      return ctx.metas.filter((m) => m.layer === 'window-treatments').length;
    };
    expect(treated()).toBeGreaterThan(0);
    expect(treated({ curtains: 'none', blinds: 'none' })).toBeGreaterThan(0);
    expect(treated({ blinds: 'roman' })).toBe(0);
    expect(treated({ curtains: 'panels' })).toBe(0);
  });
});

describe('build cache', () => {
  it('reuses an unchanged opening and rebuilds one whose data, wall or paint changed', () => {
    const plan = roomPlan();
    const a = place(plan.d, plan.ext, 'double-hung', { offset: 60 });
    place(plan.d, plan.int, 'hinged');
    const app = fakeApp(plan.d);
    const build = (): Build3DContext & Built => {
      const ctx = fakeCtx(app);
      for (const o of app.store.data.openings) buildOpening3d(ctx, o, openingFrame(app, o)!);
      return ctx;
    };
    const first = build();
    const h0 = buildCacheStats.hits;
    const second = build();
    expect(buildCacheStats.hits - h0).toBe(2);
    expect(second.meshes.map((m) => m.geometry)).toEqual(first.meshes.map((m) => m.geometry));
    // Painting the window rebuilds it (materials are part of the key) but not the door.
    app.store.commit((d) => (d.materials[`${a.id}:frame`] = 'metal-black'));
    const m0 = buildCacheStats.misses;
    build();
    expect(buildCacheStats.misses - m0).toBe(1);
    app.store.commit((d) => (d.openings.find((o) => o.id === a.id)!.width = 30));
    const m1 = buildCacheStats.misses;
    build();
    expect(buildCacheStats.misses - m1).toBe(1);
  });
});

describe('registration', () => {
  it('registers every style and replaces the core ones in init', () => {
    for (const s of STYLE_SPECS.filter((x) => !x.core)) expect(openingStyles.get(s.id)?.label).toBe(s.label);
    features.get('door-window-library')!.init!({} as App);
    for (const s of STYLE_SPECS.filter((x) => x.core)) expect(openingStyles.get(s.id)?.label).toBe(s.label);
  });
});

describe('sides and rules', () => {
  it('finds the exterior side from the rooms', () => {
    const plan = roomPlan();
    const o = place(plan.d, plan.ext, 'double-hung');
    const app = fakeApp(plan.d);
    const op = app.store.opening(o.id)!;
    const f = openingFrame(app, op)!;
    const s = sideInfo(app, op, f.wall, f.u, f.n);
    expect(s.exterior).toBe(true);
    // The exterior is below the bottom wall (larger y).
    const outward = { x: f.n.x * s.E, y: f.n.y * s.E };
    expect(outward.y).toBeGreaterThan(0.9);
    const flipped = sideInfo(app, { ...op, reverseSides: true }, f.wall, f.u, f.n);
    expect(flipped.E).toBe(-s.E);
    const inner = place(plan.d, plan.int, 'hinged');
    const app2 = fakeApp(plan.d);
    const op2 = app2.store.opening(inner.id)!;
    const f2 = openingFrame(app2, op2)!;
    expect(sideInfo(app2, op2, f2.wall, f2.u, f2.n).exterior).toBe(false);
  });

  it('makes hinged and pocket doors a pair at 4 feet (Chief rule) and bifolds four panels over 3 feet', () => {
    const base = { id: 'x', wallId: 'w', kind: 'door' as const, offset: 0, height: 80, sill: 0 };
    expect(resolve({ ...base, width: 47 }).pair).toBe(false);
    expect(resolve({ ...base, width: 48 }).pair).toBe(true);
    expect(resolve({ ...base, width: 48, style: 'door-pocket' }).pair).toBe(true);
    expect(resolve({ ...base, width: 36, style: 'door-bifold-2' }).bifoldPanels).toBe(2);
    expect(resolve({ ...base, width: 48, style: 'door-bifold-2' }).bifoldPanels).toBe(4);
    expect(resolve({ ...base, width: 60, style: 'door-double' }).pair).toBe(true);
  });

  it('falls back to the kind default for unknown styles', () => {
    expect(specFor({ id: 'x', wallId: 'w', kind: 'window', style: 'nope', offset: 0, width: 30, height: 30, sill: 30 }).id).toBe('double-hung');
    expect(specFor({ id: 'x', wallId: 'w', kind: 'door', style: 'window-bay', offset: 0, width: 30, height: 30, sill: 0 }).id).toBe('hinged');
  });

  it('hands doors from the side they swing away from', () => {
    // Wall a->b runs left to right on screen; swinging toward its left normal (down the screen),
    // the viewer stands above the wall looking down: end a is on their right.
    expect(doorHand({})).toBe('RH');
    expect(doorHand({ hingeAtB: true })).toBe('LH');
    expect(doorHand({ swingRight: true })).toBe('LH');
    expect(doorHand({ swingRight: true, hingeAtB: true })).toBe('RH');
  });
});

describe('schedules and estimating', () => {
  it('sums similar rows and lists every opening of the sample house', () => {
    const app = fakeApp(samplePlan());
    const infos = collectOpenings(app);
    expect(infos).toHaveLength(app.store.data.openings.length);
    const doorSchedule = app.store.data.openings.filter((o) => o.kind !== 'window').length;
    // Rows come from the registered schedules.
    const doors = schedules.get('door-schedule')!.rows(app);
    const windows = schedules.get('window-schedule')!.rows(app);
    expect(doors.reduce((s, r) => s + Number(r.qty), 0)).toBe(doorSchedule);
    expect(windows.reduce((s, r) => s + Number(r.qty), 0)).toBe(app.store.data.openings.length - doorSchedule);
    expect(doors.length).toBeLessThan(doorSchedule);
    expect(doors[0].mark).toBe('D1');
    expect(String(windows[0].mark)).toMatch(/^W\d+$/);
    for (const r of [...doors, ...windows]) expect(String(r.size)).toMatch(/^\d{4,6}$/);
    app.prefs.set('doorWindowLibrary.sumSimilar', false);
    expect(schedules.get('door-schedule')!.rows(app)).toHaveLength(doorSchedule);
    expect(handing(infos.find((i) => i.o.kind === 'door')!)).toMatch(/LH|RH|Pair/);
  });

  it('estimates units, hardware and trim in Chief categories', () => {
    const app = fakeApp(samplePlan());
    const lines = estimateLines(app);
    const cats = new Set(lines.map((l) => l.category));
    for (const c of ['Doors', 'Windows', 'Interior Trim', 'Exterior Trim']) expect(cats.has(c)).toBe(true);
    for (const l of lines) {
      expect(l.qty).toBeGreaterThan(0);
      expect(Number.isFinite(l.qty)).toBe(true);
    }
    const units = lines.filter((l) => (l.category === 'Doors' || l.category === 'Windows') && l.code.startsWith('dwl-') && !l.code.startsWith('dwl-hw'));
    expect(units.reduce((s, l) => s + l.qty, 0)).toBe(app.store.data.openings.length);
    expect(lines.some((l) => l.unit === 'lf' && l.category === 'Interior Trim')).toBe(true);
    expect(lines.some((l) => l.code === 'dwl-hw-entry')).toBe(true);
  });
});

describe('properties', () => {
  function editableApp(): { app: App; o: Opening } {
    const plan = roomPlan();
    const o = place(plan.d, plan.ext, 'double-hung');
    const base = fakeApp(plan.d);
    const toasts: string[] = [];
    const app = { ...base, ui: { toast: (m: string) => toasts.push(m), refreshPanels() {} }, editor: { zoom: 1, deleteSelection() {} } } as unknown as App;
    return { app, o };
  }
  const field = (sections: { fields: unknown[] }[], label: string) =>
    sections.flatMap((s) => s.fields as { label?: string; set?: (v: unknown) => void }[]).find((f) => f.label === label)!;

  it('offers grouped sections and edits arch, lites and casing as single undo steps', () => {
    const { app, o } = editableApp();
    const sections = [...mainSection(app, app.store.opening(o.id)!), ...extraSections(app, app.store.opening(o.id)!)];
    // Chief's Window Specification panels, in order.
    const panels = [...new Set(sections.map((s) => s.panel))];
    expect(panels).toEqual(['General', 'Options', 'Casing', 'Lintel', 'Sill/Threshold', 'Sash', 'Frame', 'Lites', 'Arch', 'Treatments', 'Shutters', 'Rough Opening', 'Framing', 'Energy Values', 'Label']);
    expect(sections[0].title).toBe('Double-Hung Window');
    field(sections, 'Arch').set!('elliptical');
    expect(app.store.opening(o.id)!.arch?.type).toBe('elliptical');
    field(sections, 'Lites (muntins)').set!('prairie');
    expect(app.store.opening(o.id)!.lites).toBe('prairie');
    field(sections, 'Profile').set!('craftsman');
    expect(app.store.opening(o.id)!.casing?.style).toBe('craftsman');
    app.store.undo();
    expect(app.store.opening(o.id)!.casing).toBeUndefined();
    field(sections, 'Size preset').set!('24x36');
    expect([app.store.opening(o.id)!.width, app.store.opening(o.id)!.height]).toEqual([24, 36]);
  });

  it('measures the free wall beside an opening for pocket doors', () => {
    const plan = roomPlan();
    const a = place(plan.d, plan.int, 'door-pocket', { offset: 100 });
    const b = place(plan.d, plan.int, 'hinged', { offset: 160 });
    const w = plan.d.walls.find((x) => x.id === plan.int)!;
    // a spans 84..116, b spans 142..178.
    expect(roomBeside(a, w, plan.d.openings, 1)).toBeCloseTo(26, 6);
    expect(roomBeside(a, w, plan.d.openings, -1)).toBeCloseTo(84 - w.thickness / 2, 6);
    expect(roomBeside(b, w, plan.d.openings, -1)).toBeCloseTo(26, 6);
  });
});
