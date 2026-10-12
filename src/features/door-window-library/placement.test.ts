// Chief Architect placement rules for the Build > Door / Window tools: each
// tool places its own type from its defaults (never the last library style),
// doors swing toward the clicked side, press-and-drag picks the hinge, a
// library door fills a doorway; Door/Window Defaults (interior / exterior,
// per type, dynamic options); the swing handle; labels and schedule callouts.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { DrawingBuilder } from '../../core/drawing';
import { addWall, emptyPlan, migrate, PlanStore, type Opening, type PlanData } from '../../core/model';
import { commands, drawers, schedules, tools, type Build3DContext, type ToolPointer } from '../../core/registry';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import './index';
import { openingFrame } from '../openings/index';
import { defaultsSource } from './defaults';
import { buildOpening3d } from './model3d';
import { canMull, explodeMulled, makeMulled, MULLION } from './mulled';
import { bayComponents, bayPolyline, componentLabel } from './bays';
import { drawOpening2d } from './plan2d';
import { autoLabel, editDefaults } from './props';
import { hingedLeaves, resolve, slotDefault } from './resolve';
import { scheduleMarks } from './schedules';
import { windowLabel } from './shapes';
import { swingDrag } from './edit';
import { readableAngle } from './index';

/** A closed 30' x 20' room: outside walls 6", a 4.5" partition at x = 180. */
function roomPlan(): PlanData {
  const d = emptyPlan();
  const P = (x: number, y: number) => ({ x, y });
  const pts = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addWall(d, d.levels[0].id, pts[i], pts[(i + 1) % 4], 6, 108);
  addWall(d, d.levels[0].id, P(180, 0), P(180, 240), 4.5, 108);
  return d;
}

interface TestApp extends App {
  toasts: string[];
}

function testApp(d = roomPlan()): TestApp {
  const store = new PlanStore();
  store.load(d);
  const prefs = new Map<string, unknown>();
  const app = {
    store,
    levelId: store.data.levels[0].id,
    editor: { zoom: 1, selectDoubleClick() {}, requestDraw() {} },
    prefs: { get: (k: string) => prefs.get(k), set: (k: string, v: unknown) => prefs.set(k, v) },
    ui: { toast: (m: string) => app.toasts.push(m), refreshPanels() {} },
    toasts: [] as string[],
    selection: [] as { type: string; id: string }[],
    select(s: { type: string; id: string } | null) {
      app.selection = s ? [s] : [];
    },
    tool: 'select',
    setTool(id: string) {
      tools.get(app.tool)?.deactivate?.(app as unknown as App);
      app.tool = id;
      tools.get(id)?.activate?.(app as unknown as App);
    },
    runCommand(id: string) {
      void commands.get(id)!.run(app as unknown as App);
    },
  };
  defaultsSource.get = () => store.data.settings.openingDefaults;
  return app as unknown as TestApp;
}

const ptr = (x: number, y: number): ToolPointer => ({ p: { x, y }, screen: { x: 0, y: 0 }, button: 0, shift: false, ctrl: false, alt: false, snap: () => ({ p: { x, y } }) as never });

function click(app: App, x: number, y: number, drag?: { x: number; y: number }): void {
  const t = tools.get(app.tool)!;
  t.pointerMove?.(app, ptr(x, y));
  t.pointerDown?.(app, ptr(x, y));
  if (drag) t.pointerMove?.(app, ptr(drag.x, drag.y));
  t.pointerUp?.(app, ptr(drag?.x ?? x, drag?.y ?? y));
}

const last = (app: App): Opening => app.store.data.openings[app.store.data.openings.length - 1];

describe('Build tools place their own type', () => {
  it('Hinged Door places a hinged door after a Fixed Door or a library slab door (no remembered style)', () => {
    const app = testApp();
    app.runCommand('dwl.place.door-fixed');
    click(app, 60, 4);
    expect(last(app).style).toBe('door-fixed');
    app.setTool('door');
    click(app, 184, 60);
    expect(last(app).style).toBe('hinged');
    app.runCommand('dwl.place.door-slab');
    click(app, 184, 180);
    expect(last(app).style).toBe('door-slab');
    app.setTool('door');
    click(app, 300, 236);
    expect(last(app).style).not.toBe('door-slab');
  });

  it('Doorway, Bay Window and Window keep their own type after niches, box windows and library windows', () => {
    const app = testApp();
    app.runCommand('dwl.place.window-niche');
    click(app, 270, 238);
    app.setTool('opening');
    click(app, 176, 180);
    expect(last(app).style).toBe('cased-opening');
    app.runCommand('dwl.place.window-box');
    click(app, 300, 2);
    app.setTool('bay-window');
    click(app, 362, 120);
    expect(last(app).style).toBe('window-bay');
    app.runCommand('dwl.place.window-casement');
    click(app, 90, 2);
    app.setTool('window');
    click(app, -2, 120);
    expect(last(app).style).toBe('double-hung');
  });

  it('uses the Interior Door Defaults inside and the Exterior Door Defaults in an outside wall', () => {
    const app = testApp();
    app.setTool('door');
    click(app, 184, 60);
    expect([last(app).style, last(app).width, last(app).location]).toEqual(['hinged', 32, 'interior']);
    click(app, 60, 4);
    expect([last(app).style, last(app).width, last(app).location]).toEqual(['door-half-lite', 36, 'exterior']);
    // Sliding Door: bypass doors inside, a glass patio door outside.
    app.setTool('sliding-door');
    click(app, 184, 160);
    expect(last(app).style).toBe('door-bypass');
    click(app, 250, 236);
    expect(last(app).style).toBe('door-sliding-2');
  });

  it('places a type from its edited defaults (Build > Door > Pocket Door)', () => {
    const app = testApp();
    editDefaults(app, 'pocket', (x) => {
      x.width = 30;
      x.height = 84;
    });
    app.runCommand('dwl.place.door-pocket');
    click(app, 184, 120);
    expect([last(app).style, last(app).width, last(app).height]).toEqual(['door-pocket', 30, 84]);
    expect(commands.get('dwl.place.door-pocket')!.checked!(app)).toBe(true);
  });
});

describe('door swing and hinge', () => {
  it('swings toward the side of the wall clicked nearest', () => {
    const app = testApp();
    app.setTool('door');
    // Partition a (180, 0) -> b (180, 240): its left normal points to -x.
    click(app, 184, 60);
    expect(last(app).swingRight).toBe(true);
    click(app, 176, 180);
    expect(last(app).swingRight).toBeFalsy();
  });

  it('press and drag toward a jamb puts the hinges there', () => {
    const app = testApp();
    app.setTool('door');
    click(app, 184, 100, { x: 184, y: 125 });
    expect(last(app).hingeAtB).toBe(true);
    click(app, 184, 200, { x: 184, y: 175 });
    expect(last(app).hingeAtB).toBeFalsy();
  });

  it('a library door clicked on a doorway goes into it; a door tool click on a door selects it', () => {
    const app = testApp();
    app.setTool('opening');
    click(app, 176, 180);
    const doorway = last(app);
    const n = app.store.data.openings.length;
    app.runCommand('dwl.place.door-slab');
    click(app, 181, 180);
    expect(app.store.data.openings).toHaveLength(n);
    const filled = app.store.opening(doorway.id)!;
    expect([filled.kind, filled.style, filled.width, filled.offset]).toEqual(['door', 'door-slab', doorway.width, doorway.offset]);
    app.setTool('door');
    click(app, 181, 180);
    expect(app.store.data.openings).toHaveLength(n);
    expect(app.selection).toEqual([{ type: 'opening', id: doorway.id }]);
  });

  it('the swing handle sets hinge, swing side and angle, snapping closed and to 90°', () => {
    const o = { offset: 100, width: 36 };
    const a = { x: 0, y: 0 };
    const u = { x: 1, y: 0 };
    // Left normal of +x is -y on screen... perp(u) = (-u.y, u.x) = (0, 1).
    const at90 = swingDrag(o, a, u, { x: 82.75, y: 34.5 }, false);
    expect([at90.hingeAtB, at90.swingRight, at90.angle]).toEqual([false, false, 90]);
    expect(swingDrag(o, a, u, { x: 117, y: 1 }, false).angle).toBe(0);
    const right = swingDrag(o, a, u, { x: 117.25, y: -34 }, false);
    expect([right.hingeAtB, right.swingRight, right.angle]).toEqual([true, true, 90]);
    expect(swingDrag(o, a, u, { x: 82.75 + 24.4, y: 24.4 }, false).angle).toBe(45);
  });
});

describe('dynamic defaults', () => {
  it('options a door has not set follow its type defaults; its own values win', () => {
    const app = testApp();
    app.setTool('door');
    click(app, 184, 60);
    const id = last(app).id;
    expect(resolve(app.store.opening(id)!).casing.style).toBe('colonial');
    editDefaults(app, 'door-interior', (x) => {
      x.casing = { style: 'craftsman', width: 4.5, interior: true, exterior: true };
      x.showOpen3d = false;
    });
    const r = resolve(app.store.opening(id)!);
    expect([r.casing.style, r.casing.width, r.showOpen3d]).toEqual(['craftsman', 4.5, false]);
    app.store.commit((d) => (d.openings.find((o) => o.id === id)!.showOpen3d = true));
    expect(resolve(app.store.opening(id)!).showOpen3d).toBe(true);
    // Exterior doors follow their own defaults.
    click(app, 60, 4);
    expect(resolve(last(app)).casing.style).not.toBe('craftsman');
  });

  it('Door Panels overrides the 4-foot pair rule', () => {
    const base = { id: 'x', wallId: 'w', kind: 'door' as const, offset: 0, height: 80, sill: 0 };
    expect(resolve({ ...base, width: 36, doorPanels: 'double' }).pair).toBe(true);
    expect(resolve({ ...base, width: 60, doorPanels: 'single' }).pair).toBe(false);
  });

  it('migrates old plans: pass-throughs become windows, the old door size seeds the hinged defaults', () => {
    const d = roomPlan();
    d.settings.door = { width: 30, height: 84 };
    d.openings.push({ id: 'pt', wallId: d.walls[4].id, kind: 'opening', style: 'opening-pass-through', offset: 100, width: 48, height: 40, sill: 36 });
    const m = migrate(JSON.parse(JSON.stringify(d)));
    expect(m.openings.find((o) => o.id === 'pt')!.kind).toBe('window');
    expect(m.settings.openingDefaults?.['door-interior']).toEqual({ width: 30, height: 84 });
  });
});

describe('labels and schedule callouts', () => {
  it('writes window labels with the type and keeps text readable from the bottom or right', () => {
    expect(windowLabel(36, 48, 'double-hung', false)).toBe('3040 DH');
    expect(windowLabel(36, 60, 'single-hung', false)).toBe('3050 SH');
    expect(windowLabel(48, 40, 'pass-through', false)).toBe('4034 PT');
    const deg = (a: number): number => Math.round((readableAngle(a) * 180) / Math.PI);
    expect(deg(Math.PI / 2)).toBe(-90);
    expect(deg(-Math.PI / 2)).toBe(-90);
    expect(deg(Math.PI)).toBe(0);
    expect(deg((3 * Math.PI) / 4)).toBe(-45);
  });

  it('numbers doors and windows (D1, W1) and draws the callouts on the label layers', () => {
    const app = testApp();
    app.setTool('door');
    click(app, 184, 60);
    click(app, 184, 180);
    app.setTool('window');
    click(app, 300, 4);
    const marks = scheduleMarks(app);
    const [d1, d2, w1] = app.store.data.openings.map((o) => marks.get(o.id));
    expect([d1, d2, w1]).toEqual(['D1', 'D1', 'W1']);
    const d = new DrawingBuilder('t');
    drawers.get('door-window-labels')!.draw(app, d, app.store.data.levels[0], { ghost: false, print: false, zoom: 1 });
    const texts = d.prims.filter((p) => p.k === 'text').map((p) => (p.k === 'text' ? `${p.layer}:${p.text}` : ''));
    expect(texts).toContain('door-labels:D1');
    expect(texts).toContain('window-labels:W1');
    expect(texts).toContain('window-labels:3040 DH');
    // Label Format "Use Label" turns the callouts off.
    app.store.commit((x) => (x.settings.scheduleLabels = { door: { format: 'label' }, window: { format: 'label' } }));
    const d2b = new DrawingBuilder('t');
    drawers.get('door-window-labels')!.draw(app, d2b, app.store.data.levels[0], { ghost: false, print: false, zoom: 1 });
    expect(d2b.prims.some((p) => p.k === 'text' && /^[DW]\d+$/.test(p.text))).toBe(false);
  });
});

describe('mulled units', () => {
  function twoWindows(): { app: TestApp; ids: string[] } {
    const app = testApp();
    app.setTool('window');
    click(app, 100, -2);
    const a = last(app).id;
    click(app, 142, -2);
    const b = last(app).id;
    app.setTool('select');
    return { app, ids: [a, b] };
  }

  it('Make Mulled Unit joins side-by-side windows into one unit with one label and one schedule row', () => {
    const { app, ids } = twoWindows();
    const [a, b] = ids.map((id) => app.store.opening(id)!);
    expect(canMull([a, b])).toBe(true);
    let unitId: string | null = null;
    app.store.commit((d) => (unitId = makeMulled(d, ids)));
    expect(app.store.data.openings).toHaveLength(1);
    const unit = app.store.opening(unitId!)!;
    expect(unit.mulled?.components).toHaveLength(2);
    expect(unit.width).toBe(36 + MULLION + 36);
    expect(unit.kind).toBe('window');
    expect(autoLabel(unit)).toBe('6240 DH');
    const rows = schedules.get('window-schedule')!.rows(app);
    expect(rows).toHaveLength(1);
    expect(String(rows[0].style)).toMatch(/^Mulled Unit \(Double-Hung Window \+ Double-Hung Window\)/);
    // Drawn and built as its components, every mesh selecting the unit (or its wall).
    const f = openingFrame(app, unit)!;
    const d = new DrawingBuilder('t');
    drawOpening2d(app, d, unit, f);
    expect(d.prims.length).toBeGreaterThan(10);
    const metas: { ref?: { id: string } }[] = [];
    const ctx = {
      app,
      plan: app.store.data,
      store: app.store,
      add: (_o: unknown, m: { ref?: { id: string } }) => metas.push(m),
      mat: () => new THREE.MeshStandardMaterial(),
      prism: () => null,
      addBlocker() {},
      addWalkSurface() {},
      addLight() {},
      elevation: () => 0,
      floorHoles: () => [],
    } as unknown as Build3DContext;
    buildOpening3d(ctx, unit, f);
    expect(metas.length).toBeGreaterThan(2);
    for (const m of metas) expect([unit.id, f.wall.id]).toContain(m.ref?.id);
  });

  it('a unit with a door is treated as a door; Explode Mulled Unit splits it again', () => {
    const app = testApp();
    app.setTool('door');
    click(app, 100, 4);
    const door = last(app).id;
    app.runCommand('dwl.place.door-fixed');
    click(app, 130, 4);
    const side = last(app).id;
    let unitId: string | null = null;
    app.store.commit((d) => (unitId = makeMulled(d, [door, side])));
    expect(app.store.opening(unitId!)!.kind).toBe('door');
    expect(schedules.get('door-schedule')!.rows(app).some((r) => String(r.style).startsWith('Mulled Unit'))).toBe(true);
    let out: string[] = [];
    app.store.commit((d) => (out = explodeMulled(d, unitId!)));
    expect(out).toHaveLength(2);
    const parts = out.map((id) => app.store.opening(id)!).sort((p, q) => p.offset - q.offset);
    expect(parts[1].offset - parts[1].width / 2 - (parts[0].offset + parts[0].width / 2)).toBeCloseTo(MULLION, 6);
    expect(parts.map((p) => p.style)).toEqual(['door-half-lite', 'door-fixed']);
  });

  it('only mulls openings in one wall within 24"', () => {
    const { app, ids } = twoWindows();
    app.store.commit((d) => (d.openings.find((o) => o.id === ids[1])!.offset = 30));
    expect(canMull(ids.map((id) => app.store.opening(id)!))).toBe(false);
  });
});

describe('bay, box and bow windows', () => {
  function bayApp(): { app: TestApp; id: string } {
    const app = testApp();
    app.setTool('bay-window');
    click(app, 362, 120);
    app.setTool('select');
    return { app, id: last(app).id };
  }

  function meshBounds(app: App, o: Opening): THREE.Box3 {
    const f = openingFrame(app, o)!;
    const box = new THREE.Box3();
    const ctx = {
      app,
      plan: app.store.data,
      store: app.store,
      add: (m: THREE.Object3D) => box.expandByObject(m),
      mat: () => new THREE.MeshStandardMaterial(),
      prism: () => null,
      addBlocker() {},
      addWalkSurface() {},
      addLight() {},
      elevation: () => 0,
      floorHoles: () => [],
    } as unknown as Build3DContext;
    buildOpening3d(ctx, o, f);
    return box;
  }

  it('lays the sides out at the Bay Angle (bay 45°, box 90°), keeping a front at least a foot wide', () => {
    const at = (pts: { x: number; y: number }[]) => pts.map((p) => [Math.round(p.x * 100) / 100, Math.round(p.y * 100) / 100]);
    expect(at(bayPolyline('bay', 72, 0, 16, 0))).toEqual([[-36, 0], [-20, 16], [20, 16], [36, 0]]);
    expect(at(bayPolyline('box', 50, 0, 18, 0))).toEqual([[-25, 0], [-25, 18], [25, 18], [25, 0]]);
    const steep = bayPolyline('bay', 72, 0, 16, 0, 60);
    expect(steep[1].x + 36).toBeCloseTo(16 / Math.tan(Math.PI / 3), 6);
    // A narrow bay keeps a 12" front: the depth gives way.
    const narrow = bayPolyline('bay', 30, 0, 16, 0, 45);
    expect(narrow[2].x - narrow[1].x).toBeCloseTo(12, 6);
    expect(narrow[1].y).toBeCloseTo(9, 6);
  });

  it('builds Center and Side component windows; double hung sides and a fixed center by default', () => {
    const { app, id } = bayApp();
    const o = app.store.opening(id)!;
    const r = resolve(o);
    expect([r.bayAngle, r.bayCenter, r.baySides, r.bayLabel]).toEqual([45, 'fixed', 'double-hung', 'single']);
    const comps = bayComponents('bay', o.width, 0, r);
    expect(comps.map((c) => c.unit)).toEqual(['double-hung', 'fixed', 'double-hung']);
    expect(comps.map((c) => componentLabel(c, o.height).split(' ')[1])).toEqual(['DH', 'FX', 'DH']);
    // A box has square sides; a bow's end units take the Side type.
    expect(bayComponents('box', 50, 0, { ...r, bayAngle: 90, bayDepth: 18 })).toHaveLength(3);
    const bow = bayComponents('bow', 96, 0, { ...r, bowSections: 5 });
    expect(bow.map((c) => c.unit)).toEqual(['double-hung', 'fixed', 'fixed', 'fixed', 'double-hung']);
  });

  it('casement components swing out when shown open in 3D', () => {
    const { app, id } = bayApp();
    app.store.commit((d) => {
      const x = d.openings.find((q) => q.id === id)!;
      x.bayCenter = 'casement';
      x.baySides = 'casement';
    });
    const closed = meshBounds(app, app.store.opening(id)!);
    app.store.commit((d) => {
      const x = d.openings.find((q) => q.id === id)!;
      x.showOpen3d = true;
      x.openAngle = 60;
    });
    const open = meshBounds(app, app.store.opening(id)!);
    // The bay projects toward +x (it is in the east wall); open sashes reach further out.
    expect(open.max.x).toBeGreaterThan(closed.max.x + 5);
  });

  it('Show Component Labels labels each component and schedules it; Suppress All Labels hides them', () => {
    const { app, id } = bayApp();
    const draw = (): string[] => {
      const d = new DrawingBuilder('t');
      drawers.get('door-window-labels')!.draw(app, d, app.store.data.levels[0], { ghost: false, print: false, zoom: 1 });
      return d.prims.filter((p) => p.k === 'text').map((p) => (p.k === 'text' ? p.text : ''));
    };
    expect(draw()).toContain(autoLabel(app.store.opening(id)!));
    expect(schedules.get('window-schedule')!.rows(app)).toHaveLength(1);
    app.store.commit((d) => (d.openings.find((q) => q.id === id)!.bayLabel = 'components'));
    const texts = draw();
    expect(texts.filter((t) => / DH$/.test(t))).toHaveLength(2);
    expect(texts.filter((t) => / FX$/.test(t))).toHaveLength(1);
    // The two sides are alike: one row of two, and the center.
    const rows = schedules.get('window-schedule')!.rows(app);
    expect(rows.map((r) => Number(r.qty)).sort()).toEqual([1, 2]);
    expect(String(rows[0].style)).toMatch(/\(Bay Window component\)$/);
    expect(texts).toContain('W1');
    expect(texts).toContain('W2');
    app.store.commit((d) => (d.openings.find((q) => q.id === id)!.bayLabel = 'none'));
    expect(draw()).toEqual([]);
    expect(schedules.get('window-schedule')!.rows(app).reduce((s, r) => s + Number(r.qty), 0)).toBe(3);
  });
});

describe('Door Swing and Opaque Glass', () => {
  const pair = { pair: true, pairSwing: 'both' as const, swingFromCenter: false };

  it('lays out one leaf, a pair at the jambs, or a pair hinged at the centre', () => {
    expect(hingedLeaves({}, { ...pair, pair: false }, -18, 18)).toEqual([{ hx: -18, len: 36, dir: 1, swings: true }]);
    expect(hingedLeaves({ hingeAtB: true }, { ...pair, pair: false }, -18, 18)[0]).toMatchObject({ hx: 18, dir: -1 });
    expect(hingedLeaves({}, pair, -30, 30).map((l) => [l.hx, l.len, l.dir, l.swings])).toEqual([
      [-30, 30, 1, true],
      [30, 30, -1, true],
    ]);
    expect(hingedLeaves({}, { ...pair, swingFromCenter: true }, -30, 30).map((l) => [l.hx, l.dir])).toEqual([
      [0, -1],
      [0, 1],
    ]);
  });

  it('Left / Right Swing Only keep the other leaf closed, as seen from the side the doors swing away from', () => {
    const swinging = (o: { swingRight?: boolean }, side: 'left' | 'right'): number[] => hingedLeaves(o, { ...pair, pairSwing: side }, -30, 30).filter((l) => l.swings).map((l) => l.hx);
    // Swinging toward the wall's left normal, the viewer's left is +x; swung the other way, it is -x.
    expect(swinging({}, 'left')).toEqual([30]);
    expect(swinging({}, 'right')).toEqual([-30]);
    expect(swinging({ swingRight: true }, 'left')).toEqual([-30]);
  });

  it('draws a double door with one fixed leaf, and opaque glass as a solid colour', () => {
    const app = testApp();
    app.runCommand('dwl.place.door-double');
    click(app, 90, 4);
    const id = last(app).id;
    const arcs = (): number => {
      const o = app.store.opening(id)!;
      const d = new DrawingBuilder('t');
      drawOpening2d(app, d, o, openingFrame(app, o)!);
      return d.prims.length;
    };
    const both = arcs();
    app.store.commit((d) => (d.openings.find((q) => q.id === id)!.pairSwing = 'left'));
    expect(arcs()).toBeLessThan(both);
    const r = resolve(app.store.opening(id)!);
    expect(slotDefault(r.spec, r, 'glass')).not.toBe('glass-opaque');
    app.store.commit((d) => (d.openings.find((q) => q.id === id)!.opaqueGlass = 'opaque'));
    const r2 = resolve(app.store.opening(id)!);
    expect(slotDefault(r2.spec, r2, 'glass')).toBe('glass-opaque');
  });
});
