// Editing walls with Select Objects the way Chief does, driven through a real
// PlanEditor: the end handles (Allowed Angles about the far end, never
// collapsing a wall, snapping back to a connected corner), the Move handle
// (perpendicular, snap grid, sticky original position, Ctrl, Alt), the walls
// joined to a moved, nudged or rotated wall extending along their own lines,
// and corner presses (a marquee from empty space; locked and hidden walls
// are left alone).

import { describe, expect, it, vi } from 'vitest';

// The inline value editor a temporary dimension opens when it takes a press (no DOM here).
vi.mock('../annotations/inline', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../annotations/inline')>()),
  openValueEditor: vi.fn(),
}));
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { dist, samePoint, type Vec2 } from '../../core/geometry';
import { addWallPieces, samplePlan, type Wall } from '../../core/model';
import { entityTypes, features, layers, type Handle, type SnapOptions, type SnapResult } from '../../core/registry';
import { EDIT_PREFS_KEY, editPrefs } from '../../core/view-colors';
import { openValueEditor } from '../annotations/inline';
import { curveChain } from './curved';

const P = (x: number, y: number): Vec2 => ({ x, y });

/**
 * A plan editor at 1 px per inch (or `zoom`) with the walls feature started
 * (its corner press hook), layers shown as the plan's layer set shows them
 * (as main.ts does: framing is off in plan) but without the automatic
 * roof's planes, which would cover the walls' outer faces, and Select
 * Objects active.
 */
async function editor(zoom = 1): Promise<TestEditor> {
  const t = await createTestEditor({ zoom });
  const app = t.app as unknown as { isLayerVisible: (id: string, setId?: string) => boolean };
  app.isLayerVisible = (id, setId) => {
    if (id === 'roof') return false;
    const d = t.app.store.data;
    const set = d.layerSets.find((s) => s.id === (setId ?? d.activeLayerSet)) ?? d.layerSets[0];
    return set?.overrides[id] ?? layers.get(id)?.visible ?? true;
  };
  features.get('walls')?.init?.(t.app);
  t.editor.invalidate();
  t.setTool('select');
  return t;
}

let revisionBase = 0;

/**
 * features/annotations keeps what is on a floor by store revision alone, so
 * a new plan at a revision another test's plan had would show that plan's
 * temporary dimensions: give this one revisions of its own.
 */
function ownRevisions(t: TestEditor): void {
  revisionBase += 1_000_000;
  t.app.store.revision += revisionBase;
}

/** Hide one more layer than the layer set does. */
function hideLayer(t: TestEditor, layer: string): void {
  const app = t.app as unknown as { isLayerVisible: (id: string, setId?: string) => boolean };
  const shown = app.isLayerVisible;
  app.isLayerVisible = (id, setId) => id !== layer && shown(id, setId);
  t.editor.invalidate();
}

/** Walls along a run of points, closed into a loop unless `open`. */
function run(t: TestEditor, pts: Vec2[], opts: { open?: boolean; thickness?: number; kinds?: (string | undefined)[] } = {}): void {
  const n = opts.open ? pts.length - 1 : pts.length;
  t.app.store.commit((d) => {
    for (let i = 0; i < n; i++) {
      const kind = opts.kinds?.[i];
      addWallPieces(d, t.app.levelId, pts[i], pts[(i + 1) % pts.length], opts.thickness ?? 6, 96, kind ? { kind } : {});
    }
  });
}

/** The 30' x 20' box most tests use: top, right, bottom and left walls. */
const BOX = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];

/** The wall from a to b, in either direction. */
function wallBetween(t: TestEditor, a: Vec2, b: Vec2): Wall | undefined {
  return t.app.store.wallsOn(t.app.levelId).find((w) => (samePoint(w.a, a) && samePoint(w.b, b)) || (samePoint(w.a, b) && samePoint(w.b, a)));
}

function select(t: TestEditor, w: Wall): void {
  t.click(P((w.a.x + w.b.x) / 2, (w.a.y + w.b.y) / 2));
  expect(t.sel()).toEqual([`wall:${w.id}`]);
}

/** Wall segments as sorted "(x,y)-(x,y)" strings with each wall's ends in a fixed order. */
function shape(t: TestEditor): string[] {
  const f = (n: number): string => String(Math.round(n * 100) / 100);
  return t.app.store
    .wallsOn(t.app.levelId)
    .map((w) => {
      const [p, q] = [w.a, w.b].sort((m, k) => m.x - k.x || m.y - k.y);
      return `(${f(p.x)},${f(p.y)})-(${f(q.x)},${f(q.y)})`;
    })
    .sort();
}

const seg = (a: Vec2, b: Vec2): string => {
  const f = (n: number): string => String(Math.round(n * 100) / 100);
  const [p, q] = [a, b].sort((m, k) => m.x - k.x || m.y - k.y);
  return `(${f(p.x)},${f(p.y)})-(${f(q.x)},${f(q.y)})`;
};

/** Every wall end meets exactly one other wall end (a closed loop with no open corner). */
function cornersClosed(t: TestEditor): boolean {
  const walls = t.app.store.wallsOn(t.app.levelId);
  return walls.every((w) => [w.a, w.b].every((p) => walls.filter((o) => o !== w && (samePoint(o.a, p) || samePoint(o.b, p))).length === 1));
}

/** An open run of walls has exactly two free ends (no corner came apart). */
function cornersClosedOpen(t: TestEditor): boolean {
  const walls = t.app.store.wallsOn(t.app.levelId);
  const free = walls.flatMap((w) => [w.a, w.b].map((p) => walls.filter((o) => o !== w && (samePoint(o.a, p) || samePoint(o.b, p))).length)).filter((n) => n === 0).length;
  return free === 2;
}

describe('walls joined to a moved wall', () => {
  it('extend along their own lines when the Move handle is dragged (a bay keeps its 45° walls)', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(60, 60), P(180, 60), P(240, 0)]);
    const front = wallBetween(t, P(60, 60), P(180, 60))!;
    const side = wallBetween(t, P(0, 0), P(60, 60))!;
    // A window in a 45° wall, 30" from the back wall's corner.
    t.app.store.commit((d) => d.openings.push({ id: 'win', wallId: side.id, kind: 'window', offset: 30, width: 24, height: 36, sill: 36 }));
    const at = (): Vec2 => {
      const o = t.app.store.data.openings.find((x) => x.id === 'win')!;
      const w = t.app.store.wall(o.wallId)!;
      const L = dist(w.a, w.b);
      return P(w.a.x + ((w.b.x - w.a.x) / L) * o.offset, w.a.y + ((w.b.y - w.a.y) / L) * o.offset);
    };
    const before = at();
    select(t, front);
    t.drag(P(120, 60), P(120, 84));
    expect(shape(t)).toEqual([seg(P(0, 0), P(240, 0)), seg(P(0, 0), P(84, 84)), seg(P(84, 84), P(156, 84)), seg(P(156, 84), P(240, 0))].sort());
    // The window stays where it was in the stretched wall.
    expect(at().x).toBeCloseTo(before.x, 3);
    expect(at().y).toBeCloseTo(before.y, 3);
  });

  it('keep square when the wall is nudged along its own length (it only moves perpendicular)', async () => {
    const t = await editor();
    run(t, BOX);
    const before = shape(t);
    select(t, wallBetween(t, P(0, 0), P(360, 0))!);
    for (let i = 0; i < 6; i++) t.key('ArrowLeft');
    expect(shape(t)).toEqual(before);
    t.key('ArrowUp');
    expect(shape(t)).toEqual([seg(P(0, -1), P(0, 240)), seg(P(0, -1), P(360, -1)), seg(P(0, 240), P(360, 240)), seg(P(360, -1), P(360, 240))].sort());
  });

  it('extend or shorten when two joined walls move together as a group', async () => {
    const t = await editor();
    run(t, BOX);
    const top = wallBetween(t, P(0, 0), P(360, 0))!;
    const right = wallBetween(t, P(360, 0), P(360, 240))!;
    const sel = [
      { type: 'wall', id: top.id },
      { type: 'wall', id: right.id },
    ];
    t.app.store.commit((d) => {
      for (const r of sel) entityTypes.get('wall')!.translate!(d, r.id, P(12, 12), sel);
    });
    expect(shape(t)).toEqual([seg(P(0, 12), P(0, 240)), seg(P(0, 12), P(372, 12)), seg(P(0, 240), P(372, 240)), seg(P(372, 12), P(372, 240))].sort());
  });

  it("leave the doors and windows of a wall held by the walls it meets where they are (the wall can't move along itself)", async () => {
    const t = await editor();
    run(t, BOX);
    const top = wallBetween(t, P(0, 0), P(360, 0))!;
    const bottom = wallBetween(t, P(0, 240), P(360, 240))!;
    const offset = (): number => t.app.store.data.openings.find((o) => o.id === 'win')!.offset;
    const at = (): number => {
      const w = t.app.store.wall(top.id)!;
      return Math.min(w.a.x, w.b.x) + (w.a.x < w.b.x ? offset() : dist(w.a, w.b) - offset());
    };
    t.app.store.commit((d) => d.openings.push({ id: 'win', wallId: top.id, kind: 'window', offset: 100, width: 36, height: 48, sill: 30 }));
    const x0 = at();
    const before = shape(t);
    // Top and bottom walls nudged along themselves: the left and right walls hold their ends.
    select(t, top);
    t.click(P(180, 240), { shift: true });
    expect(t.sel()).toEqual([`wall:${top.id}`, `wall:${bottom.id}`]);
    const steps = t.app.store.history().undo.length;
    for (let i = 0; i < 6; i++) t.key('ArrowLeft');
    expect(shape(t)).toEqual(before);
    expect(at()).toBe(x0);
    expect(t.app.store.history().undo.length).toBe(steps);
    // A wall moved with a library object (a mixed selection) along itself.
    const moving = [
      { type: 'wall', id: top.id },
      { type: 'object', id: 'chair' },
    ];
    t.app.store.commit((d) => entityTypes.get('wall')!.translate!(d, top.id, P(48, 0), moving));
    expect(shape(t)).toEqual(before);
    expect(at()).toBe(x0);
  });

  it('carry the doors and windows of a wall with a free end along with it', async () => {
    const t = await editor();
    // An L: the long wall's left end is free, its right end meets the short wall.
    run(t, [P(0, 0), P(240, 0), P(240, 120)], { open: true });
    const long = wallBetween(t, P(0, 0), P(240, 0))!;
    t.app.store.commit((d) => d.openings.push({ id: 'door', wallId: long.id, kind: 'door', offset: 100, width: 36, height: 80, sill: 0 }));
    const x = (): number => {
      const w = t.app.store.wall(long.id)!;
      const o = t.app.store.data.openings.find((q) => q.id === 'door')!;
      return w.a.x < w.b.x ? w.a.x + o.offset : w.a.x - o.offset;
    };
    const moving = [
      { type: 'wall', id: long.id },
      { type: 'object', id: 'chair' },
    ];
    t.app.store.commit((d) => entityTypes.get('wall')!.translate!(d, long.id, P(48, 0), moving));
    expect(shape(t)).toEqual([seg(P(48, 0), P(240, 0)), seg(P(240, 0), P(240, 120))].sort());
    expect(x()).toBe(148);
  });

  it('follow a wall that nearly lines up with the moved wall instead of stopping the move', async () => {
    for (const [deg, by] of [
      [1, 36],
      [1, -36],
      [3, 24],
      [3, -24],
    ]) {
      const t = await editor();
      const far = P(120 + 200 * Math.cos((deg * Math.PI) / 180), Math.round(200 * Math.sin((deg * Math.PI) / 180) * 1000) / 1000);
      run(t, [P(0, 0), P(120, 0), far], { open: true });
      const w = wallBetween(t, P(0, 0), P(120, 0))!;
      select(t, w);
      t.drag(P(60, 0), P(60, by));
      const after = t.app.store.wall(w.id)!;
      expect(Math.min(after.a.x, after.b.x)).toBe(0);
      expect(after.a.y).toBe(by);
      expect(after.b.y).toBe(by);
      expect(dist(after.a, after.b)).toBeCloseTo(120, 3);
      expect(cornersClosedOpen(t)).toBe(true);
    }
  });

  it('follow the moved wall when a wall within about 15° of its line would turn around', async () => {
    const t = await editor();
    // A 100" wall 10° off the moved wall's line: a 24" move would slide the corner 138" along it.
    run(t, [P(0, 0), P(120, 0), P(218.481, 17.365)], { open: true });
    const w = wallBetween(t, P(0, 0), P(120, 0))!;
    select(t, w);
    t.drag(P(60, 0), P(60, 24));
    expect(shape(t)).toEqual([seg(P(0, 24), P(120, 24)), seg(P(120, 24), P(218.481, 17.365))].sort());
  });

  it('still stop a wall dragged past the walls it meets (they would turn around)', async () => {
    const t = await editor();
    run(t, BOX);
    select(t, wallBetween(t, P(0, 0), P(360, 0))!);
    t.drag(P(180, 0), P(180, 300));
    expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(4);
    expect(cornersClosed(t)).toBe(true);
    const top = t.app.store.wallsOn(t.app.levelId).find((x) => x.a.y === x.b.y && x.a.y < 240)!;
    expect(top.a.y).toBeGreaterThan(0);
  });

  it('keep their length when nudged across a wall that nearly lines up with them', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(120, 0), P(320, 3.5)], { open: true });
    const w = wallBetween(t, P(0, 0), P(120, 0))!;
    select(t, w);
    for (let i = 0; i < 12; i++) t.key('ArrowUp');
    expect(shape(t)).toEqual([seg(P(0, -12), P(120, -12)), seg(P(120, -12), P(320, 3.5))].sort());
  });
});

describe('the Move handle of a wall', () => {
  it('moves the wall in steps of the snap grid', async () => {
    const t = await editor();
    t.app.prefs.set('grid', 12);
    run(t, [P(0, 0), P(240, 0)], { open: true });
    select(t, wallBetween(t, P(0, 0), P(240, 0))!);
    t.drag(P(120, 0), P(120, 20));
    expect(shape(t)).toEqual([seg(P(0, 24), P(240, 24))]);
  });

  it('moves it freely with Grid Snaps off or Ctrl held', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(240, 0)], { open: true });
    select(t, wallBetween(t, P(0, 0), P(240, 0))!);
    t.drag(P(120, 0), P(120, 20.5), { ctrl: true });
    expect(shape(t)).toEqual([seg(P(0, 20.5), P(240, 20.5))]);
    t.app.prefs.set('snapGrid', false);
    t.drag(P(120, 20.5), P(120, 41.25));
    expect(shape(t)).toEqual([seg(P(0, 41.25), P(240, 41.25))]);
  });

  it('sticks at the original position within the snap distance', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(240, 0)], { open: true });
    select(t, wallBetween(t, P(0, 0), P(240, 0))!);
    t.drag(P(120, 0), P(120, 8));
    expect(shape(t)).toEqual([seg(P(0, 0), P(240, 0))]);
  });

  it('sticks within the Snap Distance set in Preferences > Snap Properties', async () => {
    for (const [snapDistance, by, y] of [
      [4, 8, 8],
      [30, 20, 0],
    ]) {
      const t = await editor();
      t.app.prefs.set(EDIT_PREFS_KEY, { ...editPrefs(t.app.prefs), snapDistance });
      run(t, [P(0, 0), P(240, 0)], { open: true });
      select(t, wallBetween(t, P(0, 0), P(240, 0))!);
      t.drag(P(120, 0), P(120, by));
      expect(shape(t)).toEqual([seg(P(0, y), P(240, y))]);
    }
  });

  it('moves along the wall at Allowed Angles with Alt (the Alternate behaviour)', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(240, 0)], { open: true });
    select(t, wallBetween(t, P(0, 0), P(240, 0))!);
    t.drag(P(120, 0), P(150, 3), { alt: true });
    expect(shape(t)).toEqual([seg(P(30, 0), P(270, 0))]);
    // With Angle Snaps off, Alt moves it along or across itself, whichever the pointer is nearer.
    t.app.prefs.set('snapAngles', false);
    t.drag(P(150, 0), P(160, 40), { alt: true });
    expect(shape(t)).toEqual([seg(P(30, 40), P(270, 40))]);
  });
});

describe('rotating a wall', () => {
  it('keeps its corners: the walls joined to it extend along their own lines (Make Parallel/Perpendicular)', async () => {
    const t = await editor();
    run(t, BOX);
    const right = wallBetween(t, P(360, 0), P(360, 240))!;
    const ang = (2 * Math.PI) / 180;
    t.app.store.commit((d) => entityTypes.get('wall')!.rotate!(d, right.id, ang, P(360, 120)));
    const top = wallBetween(t, P(0, 0), P(360, 0)) ?? t.app.store.wallsOn(t.app.levelId).find((w) => w.a.y === 0 && w.b.y === 0);
    expect(top).toBeDefined();
    expect(cornersClosed(t)).toBe(true);
    // The top and bottom walls stay horizontal; the right wall turned 2°.
    for (const w of t.app.store.wallsOn(t.app.levelId)) {
      if (w.id === right.id) continue;
      const horizontal = Math.abs(w.a.y - w.b.y) < 1e-6;
      const vertical = Math.abs(w.a.x - w.b.x) < 1e-6;
      expect(horizontal || vertical).toBe(true);
    }
    const r = t.app.store.wall(right.id)!;
    expect(Math.abs(Math.atan2(r.b.x - r.a.x, r.b.y - r.a.y))).toBeCloseTo(ang, 3);
  });

  it('keeps a whole selection rotated as one (corners between rotated walls stay where the rotation puts them)', async () => {
    for (const deg of [30, 90]) {
      const t = await editor();
      run(t, BOX);
      const ids = t.app.store.wallsOn(t.app.levelId).map((w) => w.id);
      const ang = (deg * Math.PI) / 180;
      t.app.store.commit((d) => {
        for (const id of ids) entityTypes.get('wall')!.rotate!(d, id, ang, P(180, 120));
      });
      expect(cornersClosed(t)).toBe(true);
      const lengths = t.app.store
        .wallsOn(t.app.levelId)
        .map((w) => Math.round(dist(w.a, w.b)))
        .sort((a, b) => a - b);
      expect(lengths).toEqual([240, 240, 360, 360]);
    }
  });

  it('by its Rotate handle turns it about its middle at Allowed Angles, keeping its corners', async () => {
    const t = await editor();
    run(t, BOX);
    const right = wallBetween(t, P(360, 0), P(360, 240))!;
    select(t, right);
    // The handle sits 18 px beside the wall's middle, outside the box; drag it about 12° clockwise.
    const r = 3 + 18;
    const turn = (12 * Math.PI) / 180;
    t.drag(P(360 + r, 120), P(360 + r * Math.cos(turn), 120 + r * Math.sin(turn)));
    const w = t.app.store.wall(right.id)!;
    // Snapped to 15°.
    expect(Math.atan2(w.a.x - w.b.x, w.b.y - w.a.y)).toBeCloseTo((15 * Math.PI) / 180, 3);
    expect(cornersClosed(t)).toBe(true);
    const top = t.app.store.wallsOn(t.app.levelId).find((x) => x.id !== right.id && x.a.y === 0 && x.b.y === 0);
    const bottom = t.app.store.wallsOn(t.app.levelId).find((x) => x.id !== right.id && x.a.y === 240 && x.b.y === 240);
    expect(top).toBeDefined();
    expect(bottom).toBeDefined();
  });

  it('keeps the corners while the group rotate handle is dragged, just as the drop does', async () => {
    const t = await editor();
    run(t, BOX);
    const left = wallBetween(t, P(0, 0), P(0, 240))!;
    const right = wallBetween(t, P(360, 0), P(360, 240))!;
    t.app.store.commit((d) => d.openings.push({ id: 'door', wallId: wallBetween(t, P(0, 0), P(360, 0))!.id, kind: 'door', offset: 100, width: 36, height: 80, sill: 0 }));
    select(t, left);
    t.click(P(360, 120), { shift: true });
    expect(t.sel()).toEqual([`wall:${left.id}`, `wall:${right.id}`]);
    const h = (t.editor as unknown as { handles(): Handle[] }).handles().find((x) => x.kind === 'rotate')!;
    // The group turns about the middle of the selection; drag its handle 15° clockwise.
    const c = P(180, 120);
    const turn = (15 * Math.PI) / 180;
    const r = P(h.p.x - c.x, h.p.y - c.y);
    const to = P(c.x + r.x * Math.cos(turn) - r.y * Math.sin(turn), c.y + r.x * Math.sin(turn) + r.y * Math.cos(turn));
    const door = (): Vec2 => {
      const o = t.app.store.data.openings.find((x) => x.id === 'door')!;
      const w = t.app.store.wall(o.wallId)!;
      const L = dist(w.a, w.b);
      return P(w.a.x + ((w.b.x - w.a.x) / L) * o.offset, w.a.y + ((w.b.y - w.a.y) / L) * o.offset);
    };
    const at = door();
    t.move(h.p, { buttons: 0 });
    t.down(h.p);
    for (let i = 1; i <= 8; i++) t.move(P(h.p.x + ((to.x - h.p.x) * i) / 8, h.p.y + ((to.y - h.p.y) * i) / 8));
    // While dragging, the top and bottom walls already extend to the turned walls; the door in the top wall stays put.
    expect(t.app.store.previewing).toBe(true);
    expect(cornersClosed(t)).toBe(true);
    expect(door().x).toBeCloseTo(at.x, 2);
    expect(door().y).toBeCloseTo(at.y, 2);
    const during = shape(t);
    t.up(to);
    expect(t.app.store.previewing).toBe(false);
    expect(shape(t)).toEqual(during);
    expect(door().x).toBeCloseTo(at.x, 2);
    const l = t.app.store.wall(left.id)!;
    expect(Math.abs(l.b.x - l.a.x) / dist(l.a, l.b)).toBeCloseTo(Math.sin(turn), 3);
    // One undo step puts the box back.
    t.app.store.undo();
    expect(shape(t)).toEqual([seg(P(0, 0), P(0, 240)), seg(P(0, 0), P(360, 0)), seg(P(0, 240), P(360, 240)), seg(P(360, 0), P(360, 240))].sort());
  });

  it('by its Rotate handle even beside a parallel wall: the handle is never under a temporary dimension', async () => {
    const cases: { zoom: number; plan: 'sample' | 'hall'; a: Vec2; b: Vec2 }[] = [];
    // The sample's y = 19' wall, whole where the x = 34' wall tees into its middle.
    for (const zoom of [0.5, 1]) cases.push({ zoom, plan: 'sample', a: P(288, 228), b: P(528, 228) });
    for (const zoom of [0.75, 1, 1.5]) for (const y of [0, 40.5]) cases.push({ zoom, plan: 'hall', a: P(0, y), b: P(96, y) });
    for (const c of cases) {
      const t = await editor(c.zoom);
      if (c.plan === 'sample') t.app.store.load(samplePlan());
      else {
        // A hallway: two 96" walls with 36" between their faces.
        run(t, [P(0, 0), P(96, 0)], { open: true, thickness: 4.5 });
        run(t, [P(0, 40.5), P(96, 40.5)], { open: true, thickness: 4.5 });
      }
      ownRevisions(t);
      t.editor.invalidate();
      const w = wallBetween(t, c.a, c.b)!;
      t.app.select({ type: 'wall', id: w.id });
      vi.mocked(openValueEditor).mockClear();
      const h = (t.editor as unknown as { handles(): Handle[] }).handles().find((x) => x.kind === 'rotate')!;
      const mid = P((c.a.x + c.b.x) / 2, (c.a.y + c.b.y) / 2);
      // Turn the handle 30° about the wall's middle, well past the drag threshold.
      const r = P(3 * (h.p.x - mid.x), 3 * (h.p.y - mid.y));
      const k = Math.PI / 6;
      t.drag(h.p, P(mid.x + r.x * Math.cos(k) - r.y * Math.sin(k), mid.y + r.x * Math.sin(k) + r.y * Math.cos(k)));
      const where = `${c.plan} (${c.a.x},${c.a.y})-(${c.b.x},${c.b.y}) at zoom ${c.zoom}`;
      expect(vi.mocked(openValueEditor).mock.calls.length, where).toBe(0);
      const x = t.app.store.wall(w.id)!;
      expect(Math.abs(Math.sin(Math.atan2(x.b.y - x.a.y, x.b.x - x.a.x))), where).toBeCloseTo(0.5, 3);
    }
  });

  it('by its Rotate handle snaps the wall itself to Allowed Angles, not the amount it turns', async () => {
    const t = await editor();
    // A lone wall at 10°: turning it back 10° straightens it.
    const ten = (10 * Math.PI) / 180;
    const b = P(Math.round(240 * Math.cos(ten) * 1000) / 1000, Math.round(240 * Math.sin(ten) * 1000) / 1000);
    run(t, [P(0, 0), b], { open: true });
    const w = wallBetween(t, P(0, 0), b)!;
    select(t, w);
    const h = (t.editor as unknown as { handles(): Handle[] }).handles().find((x) => x.kind === 'rotate')!;
    const mid = P(b.x / 2, b.y / 2);
    // The pointer turned `deg` about the wall's middle from the handle, and moved out well past the drag threshold.
    const turnBy = (deg: number): Vec2 => {
      const a = (deg * Math.PI) / 180;
      const r = P(4 * (h.p.x - mid.x), 4 * (h.p.y - mid.y));
      return P(mid.x + r.x * Math.cos(a) - r.y * Math.sin(a), mid.y + r.x * Math.sin(a) + r.y * Math.cos(a));
    };
    const angle = (): number => {
      const x = t.app.store.wall(w.id)!;
      return (Math.atan2(x.b.y - x.a.y, x.b.x - x.a.x) * 180) / Math.PI;
    };
    t.drag(h.p, turnBy(-10));
    expect(angle()).toBeCloseTo(0, 2);
    // 12° more with Shift snaps it to 45°/90° only: back to 0°.
    t.app.store.undo();
    t.drag(h.p, turnBy(12), { shift: true });
    expect(angle()).toBeCloseTo(0, 2);
    // With Angle Snaps off it turns freely: 7° more.
    t.app.store.undo();
    t.app.prefs.set('snapAngles', false);
    t.drag(h.p, turnBy(7));
    expect(angle()).toBeCloseTo(17, 1);
  });

  it('turns the same way whichever order the walls of a selection turn in', async () => {
    const shapes: string[][] = [];
    for (const order of [0, 1]) {
      const t = await editor();
      run(t, BOX);
      const ids = [wallBetween(t, P(0, 0), P(0, 240))!.id, wallBetween(t, P(0, 0), P(360, 0))!.id];
      if (order) ids.reverse();
      // The left and top walls turn 10° about the box's middle; the right and bottom walls stay.
      t.app.store.commit((d) => {
        for (const id of ids) entityTypes.get('wall')!.rotate!(d, id, Math.PI / 18, P(180, 120));
      });
      expect(cornersClosed(t)).toBe(true);
      shapes.push(shape(t));
    }
    expect(shapes[1]).toEqual(shapes[0]);
  });

  it('keeps a wall that nearly lines up with it joined (its end follows the turned wall)', async () => {
    const t = await editor();
    // The right wall is 1° off the left one's line.
    run(t, [P(0, 0), P(120, 0), P(320, 3.5)], { open: true });
    const w = wallBetween(t, P(0, 0), P(120, 0))!;
    t.app.store.commit((d) => entityTypes.get('wall')!.rotate!(d, w.id, Math.PI / 90, P(60, 0)));
    expect(cornersClosedOpen(t)).toBe(true);
    const x = t.app.store.wall(w.id)!;
    expect(dist(x.a, x.b)).toBeCloseTo(120, 2);
  });

  it('leaves the walls a turned pasted copy lands on alone (Transform/Replicate)', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(120, 0)], { open: true });
    const w = wallBetween(t, P(0, 0), P(120, 0))!;
    const type = entityTypes.get('wall')!;
    const clip = JSON.parse(JSON.stringify(type.copy!(t.app, w.id)));
    // A copy moved its length to the right and turned 90° about its centre, as Replicate does it.
    t.app.store.commit((d) => {
      const id = type.paste!(d, clip, t.app.levelId, P(120, 0))!;
      type.rotate!(d, id, Math.PI / 2, P(180, 0));
    });
    expect(shape(t)).toEqual([seg(P(0, 0), P(120, 0)), seg(P(180, -60), P(180, 60))].sort());
  });
});

describe('turning many walls at once', () => {
  /** A grid of n x n rooms 120" square, walls split where they cross. */
  function rooms(t: TestEditor, n: number): void {
    t.app.store.commit((d) => {
      for (let i = 0; i <= n; i++) {
        addWallPieces(d, t.app.levelId, P(0, i * 120), P(n * 120, i * 120), 6, 96);
        addWallPieces(d, t.app.levelId, P(i * 120, 0), P(i * 120, n * 120), 6, 96);
      }
    });
  }

  /** Turn `ids` by 15° about the grid's middle in one commit; how many times it read an entry of the plan's wall list, per wall in the plan. */
  function readsPerWall(t: TestEditor, n: number, ids: string[]): number {
    const walls = t.app.store.data.walls.length;
    let reads = 0;
    t.app.store.commit((d) => {
      const raw = d.walls;
      d.walls = new Proxy(raw, {
        get(target, k, r) {
          if (typeof k === 'string' && /^\d+$/.test(k)) reads++;
          return Reflect.get(target, k, r);
        },
      });
      try {
        for (const id of ids) entityTypes.get('wall')!.rotate!(d, id, Math.PI / 12, P(n * 60, n * 60));
      } finally {
        d.walls = raw;
      }
    });
    return reads / walls;
  }

  it('works out each corner from the walls near it, not the whole plan: an edit takes time in proportion to the plan (a whole floor or one row of rooms)', async () => {
    for (const row of [false, true]) {
      const per: number[] = [];
      for (const n of [4, 10]) {
        const t = await editor();
        rooms(t, n);
        const walls = t.app.store.wallsOn(t.app.levelId);
        // The whole floor, or the walls of the first row of rooms (its corners with the rest follow along their lines).
        const ids = walls.filter((w) => !row || Math.max(w.a.y, w.b.y) <= 120).map((w) => w.id);
        per.push(readsPerWall(t, n, ids));
      }
      // Six times the walls (and over twice the turned walls in a row): a scan of the plan per turn would read that much more per wall.
      expect(per[1]).toBeLessThan(per[0] * 2);
    }
  });

  it('turns a whole floor as one: every corner and T stays joined, whichever wall turns first', async () => {
    // The grid's outside walls stay whole where its inside walls tee into them.
    for (const reversed of [false, true]) {
      const t = await editor();
      rooms(t, 3);
      const L = t.app.levelId;
      const lengths = (): number[] => t.app.store.wallsOn(L).map((w) => Math.round(dist(w.a, w.b) * 100) / 100).sort((a, b) => a - b);
      const tees = (): number => [...t.app.store.teeStems(L).values()].flat().length;
      const before = lengths();
      expect(tees()).toBe(8);
      t.app.store.commit((d) => {
        const walls = reversed ? [...d.walls].reverse() : [...d.walls];
        for (const w of walls) entityTypes.get('wall')!.rotate!(d, w.id, Math.PI / 12, P(180, 180));
      });
      expect(lengths(), `${reversed}`).toEqual(before);
      expect(tees(), `${reversed}`).toBe(8);
      expect(t.app.store.rooms(L), `${reversed}`).toHaveLength(9);
    }
  });
});

describe('a wall teeing into a moved or turned wall', () => {
  /** The box with a closet wall from the middle of the top wall at x = `x` down to y = 60, a door in it at 30. */
  function closet(t: TestEditor, x: number): Wall {
    run(t, BOX);
    run(t, [P(x, 0), P(x, 60)], { open: true, thickness: 4.5 });
    const stem = wallBetween(t, P(x, 0), P(x, 60))!;
    t.app.store.commit((d) => void d.openings.push({ id: 'door1', wallId: stem.id, kind: 'door', offset: 30, width: 32, height: 80, sill: 0 }));
    expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(5);
    return stem;
  }

  /** The closet wall is still there, at least its shortest length, running down from the top wall to (x, 60) with its door. */
  function kept(t: TestEditor, stemId: string, x: number, why: string): void {
    const s = t.app.store.wall(stemId);
    expect(s, why).toBeDefined();
    const [top, far] = samePoint(s!.b, P(x, 60)) ? [s!.a, s!.b] : [s!.b, s!.a];
    expect(samePoint(far, P(x, 60)), why).toBe(true);
    expect(far.y - top.y, why).toBeGreaterThanOrEqual(Math.max(1, s!.thickness / 2) - 1e-6);
    expect(t.app.store.data.openings.map((o) => o.id), why).toEqual(['door1']);
  }

  it('stops the Move handle before the wall it tees into would make it vanish or turn around', async () => {
    for (const by of [60, 66, 80]) {
      const t = await editor();
      t.app.prefs.set('snapGrid', false);
      t.app.prefs.set('snapObjects', false);
      const stem = closet(t, 80);
      select(t, wallBetween(t, P(0, 0), P(360, 0))!);
      t.drag(P(180, 0), P(180, by), { steps: 12, ctrl: true });
      kept(t, stem.id, 80, `by ${by}`);
    }
  });

  it('stops an end handle turning the wall it tees into before it would vanish or turn around', async () => {
    for (const y of [100, 120]) {
      const t = await editor();
      t.app.prefs.set('snapObjects', false);
      const stem = closet(t, 240);
      select(t, wallBetween(t, P(0, 0), P(360, 0))!);
      t.drag(P(360, 0), P(360, y), { steps: 12, ctrl: true });
      kept(t, stem.id, 240, `to ${y}`);
    }
  });

  it('stops the Rotate handle turning the wall it tees into before it would vanish or turn around', async () => {
    const t = await editor();
    const stem = closet(t, 80);
    const top = wallBetween(t, P(0, 0), P(360, 0))!;
    select(t, top);
    const rot = entityTypes.get('wall')!.handles!(t.app, top.id).find((h) => h.kind === 'rotate')!;
    // Turned 45° about its middle, the top wall would cross the closet wall's line below its far end.
    const about = P(180, 0);
    const turn = (p: Vec2, a: number): Vec2 => P(about.x + (p.x - about.x) * Math.cos(a) - (p.y - about.y) * Math.sin(a), about.y + (p.x - about.x) * Math.sin(a) + (p.y - about.y) * Math.cos(a));
    t.drag(rot.p, turn(rot.p, -Math.PI / 4), { steps: 12 });
    kept(t, stem.id, 80, 'rotated');
  });

  it('keeps it where it is when a typed move would make it vanish or turn around', async () => {
    for (const by of [60, 80]) {
      const t = await editor();
      const stem = closet(t, 80);
      const top = wallBetween(t, P(0, 0), P(360, 0))!;
      const refs = [{ type: 'wall', id: top.id }];
      t.app.store.commit((d) => entityTypes.get('wall')!.translate!(d, top.id, P(0, by), refs));
      expect(t.app.store.wall(top.id)!.a.y, `by ${by}`).toBe(by);
      expect(shape(t).includes(seg(P(80, 0), P(80, 60))), `by ${by}`).toBe(true);
      kept(t, stem.id, 80, `by ${by}`);
    }
  });
});

describe('wall end handles', () => {
  it('never collapse a wall onto its own other end (its doors and windows would go with it)', async () => {
    const t = await editor();
    run(t, [P(0, 0), P(48, 0)], { open: true });
    const w = wallBetween(t, P(0, 0), P(48, 0))!;
    select(t, w);
    // 10 px from the far end: the joint snap used to land on it and normalization deleted the wall.
    t.drag(P(48, 0), P(10, 0));
    const after = t.app.store.wall(w.id);
    expect(after).toBeDefined();
    expect(dist(after!.a, after!.b)).toBeGreaterThanOrEqual(4);
  });

  it('turn a connected wall about its far end at Allowed Angles, carrying the corner', async () => {
    const t = await editor();
    run(t, BOX);
    const top = wallBetween(t, P(0, 0), P(360, 0))!;
    select(t, top);
    // A 2" drift of the mouse no longer tilts the wall off 0°.
    t.drag(P(360, 0), P(384, 2));
    expect(shape(t)).toEqual([seg(P(0, 0), P(0, 240)), seg(P(0, 0), P(384, 0)), seg(P(0, 240), P(360, 240)), seg(P(360, 240), P(384, 0))].sort());
  });

  it('follow Shift (45°/90° only) at a connected corner', async () => {
    const t = await editor();
    run(t, BOX);
    const top = wallBetween(t, P(0, 0), P(360, 0))!;
    select(t, top);
    t.drag(P(360, 0), P(370, 60), { shift: true });
    const w = t.app.store.wall(top.id)!;
    expect(w.a.y).toBe(0);
    expect(w.b.y).toBe(0);
    expect(w.b.x).toBe(375);
  });

  it('snap back to the existing corner when dragged less than the wall thickness', async () => {
    const t = await editor();
    run(t, BOX);
    const before = shape(t);
    select(t, wallBetween(t, P(0, 0), P(360, 0))!);
    t.drag(P(360, 0), P(364, 1));
    expect(shape(t)).toEqual(before);
  });

  it('ask the snapping for Allowed Angles first and for wall joins within the wall thickness', async () => {
    const t = await editor();
    run(t, BOX);
    const seen: SnapOptions[] = [];
    const ed = t.editor as unknown as { snap(p: Vec2, o?: SnapOptions): SnapResult };
    const orig = ed.snap.bind(t.editor);
    ed.snap = (p: Vec2, o?: SnapOptions): SnapResult => {
      seen.push(o ?? {});
      return orig(p, o);
    };
    select(t, wallBetween(t, P(0, 0), P(360, 0))!);
    t.drag(P(360, 0), P(400, 30));
    expect(seen.length).toBeGreaterThan(0);
    expect(seen.every((o) => (o as { preferAngle?: boolean }).preferAngle === true && (o as { joinDistance?: number }).joinDistance === 6)).toBe(true);
  });
});

describe('the end of a wall that tees into another', () => {
  /** A through wall (0,0)-(0,240), whole where a stem (0,120)-(120,120) meets it (as Chief keeps it). */
  function tee(t: TestEditor): Wall {
    run(t, [P(0, 0), P(0, 240)], { open: true });
    run(t, [P(0, 120), P(120, 120)], { open: true });
    expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(2);
    return wallBetween(t, P(0, 120), P(120, 120))!;
  }

  /** The through wall is still whole on x = 0 from y = 0 to 240 (not bent or turned around), and the stem meets its middle. */
  function throughWallKept(t: TestEditor, stemId: string): void {
    const walls = t.app.store.wallsOn(t.app.levelId);
    const stem = t.app.store.wall(stemId)!;
    const joint = samePoint(stem.a, P(120, 120)) ? stem.b : stem.a;
    const host = walls.filter((w) => w.id !== stemId);
    expect(host).toHaveLength(1);
    expect([host[0].a.x + 0, host[0].a.y + 0, host[0].b.x + 0, host[0].b.y + 0]).toEqual([0, 0, 0, 240]);
    expect(joint.x + 0).toBe(0);
    expect(joint.y).toBeGreaterThan(0);
    expect(joint.y).toBeLessThan(240);
  }

  it('slides along the wall it meets when its end handle is dragged; that wall is never bent or turned around', async () => {
    for (const zoom of [0.5, 1, 2]) {
      for (const by of [24, 45, 60, 130, -50, -130]) {
        const t = await editor(zoom);
        const stem = tee(t);
        select(t, stem);
        t.drag(P(0, 120), P(0, 120 + by), { steps: 12 });
        throughWallKept(t, stem.id);
        // The stem turned about its far end, which stayed.
        const s = t.app.store.wall(stem.id)!;
        expect(s.b).toEqual(P(120, 120));
        expect(s.a.y).not.toBe(120);
      }
    }
  });

  it('keeps the sample plan’s x = 24′ wall straight when the hall wall teeing into it is dragged along it', async () => {
    for (const zoom of [0.5, 1, 2]) {
      for (const by of [24, 45, 60]) {
        const t = await editor(zoom);
        t.app.store.load(samplePlan());
        t.editor.invalidate();
        // The hall wall at y = 14' and the x = 24' wall are whole where walls tee into them.
        const hall = wallBetween(t, P(288, 168), P(528, 168))!;
        const host = t.app.store.wallsOn(t.app.levelId).filter((w) => w.a.x === 288 && w.b.x === 288);
        expect(host).toHaveLength(1);
        // (A door sits in the middle of the hall wall.)
        t.app.select({ type: 'wall', id: hall.id });
        t.drag(P(288, 168), P(288, 168 + by), { steps: 12 });
        const h = t.app.store.wall(hall.id)!;
        const joint = samePoint(h.a, P(528, 168)) ? h.b : h.a;
        expect(joint.x).toBe(288);
        for (const w of host) {
          const x = t.app.store.wall(w.id)!;
          expect([x.a.x, x.b.x]).toEqual([288, 288]);
          // It still runs the way it did (not turned around).
          expect(Math.sign(x.b.y - x.a.y)).toBe(Math.sign(w.b.y - w.a.y));
        }
      }
    }
  });

  it('keeps that wall straight when the press is near the T on either wall', async () => {
    for (const [press, to] of [
      [P(3, 120), P(3, 170)],
      [P(0, 117), P(0, 167)],
      [P(0, 123), P(30, 200)],
    ]) {
      const t = await editor();
      const stem = tee(t);
      t.drag(press, to, { steps: 12 });
      throughWallKept(t, stem.id);
    }
  });

  it('slides all the way to the end of a diagonal wall it meets, stopping a shortest wall short of it (with or without Ctrl)', async () => {
    for (const ctrl of [false, true]) {
      for (const [to, end] of [
        [P(-150, -150), P(0, 0)],
        [P(450, 450), P(300, 300)],
      ]) {
        const t = await editor();
        run(t, [P(0, 0), P(300, 300)], { open: true });
        run(t, [P(150, 150), P(250, 50)], { open: true });
        expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(2);
        const stem = wallBetween(t, P(150, 150), P(250, 50))!;
        select(t, stem);
        t.drag(P(150, 150), to, { steps: 12, ctrl });
        const s = t.app.store.wall(stem.id)!;
        const joint = samePoint(s.a, P(250, 50)) ? s.b : s.a;
        // On the diagonal, 4" (the shortest wall at this zoom) from its end: not left where an earlier move put it.
        expect(Math.abs(joint.x - joint.y)).toBeLessThan(0.01);
        expect(dist(joint, end)).toBeGreaterThanOrEqual(4);
        expect(dist(joint, end)).toBeLessThan(4.01);
        expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(2);
      }
    }
  });

  it('leaves two walls that cross where they are (neither is bent)', async () => {
    const t = await editor();
    run(t, [P(0, 120), P(240, 120)], { open: true });
    run(t, [P(120, 0), P(120, 240)], { open: true });
    expect(t.app.store.wallsOn(t.app.levelId)).toHaveLength(4);
    const before = shape(t);
    t.drag(P(123, 120), P(160, 170), { steps: 12 });
    expect(shape(t)).toEqual(before);
  });
});

describe('a curved wall', () => {
  /** A curved wall drawn with its tool from (0,0) to (240,0) through (120,60); its facets in order. */
  async function arc(t: TestEditor): Promise<Wall[]> {
    features.get('walls-curved')?.init?.(t.app);
    t.setTool('curved-wall');
    t.drag(P(0, 0), P(240, 0));
    t.click(P(120, 60));
    t.setTool('select');
    const facets = t.app.store.wallsOn(t.app.levelId).filter((w) => w.curve);
    expect(facets.length).toBeGreaterThan(8);
    return curveChain(t.app.store.data, facets[0].curve!.id)!.walls;
  }

  it('has no corners between its facets: a press near one moves the whole wall, which stays curved', async () => {
    for (const zoom of [1, 3]) {
      const t = await editor(zoom);
      const facets = await arc(t);
      const n = facets.length;
      const [f6, f7] = [facets[5], facets[6]];
      const joint = [f6.a, f6.b].find((q) => samePoint(q, f7.a) || samePoint(q, f7.b))!;
      const far = samePoint(f7.a, joint) ? f7.b : f7.a;
      const L = dist(joint, far);
      // 3 px from the joint along facet 7.
      const press = P(joint.x + ((far.x - joint.x) / L) * (3 / zoom), joint.y + ((far.y - joint.y) / L) * (3 / zoom));
      t.drag(press, P(press.x, press.y + 30));
      const after = t.app.store.wallsOn(t.app.levelId);
      expect(after).toHaveLength(n);
      expect(after.filter((w) => w.curve)).toHaveLength(n);
    }
  });

  it('shows end handles only at its own two ends, none between facets', async () => {
    const t = await editor();
    const facets = await arc(t);
    const ch = curveChain(t.app.store.data, facets[0].curve!.id)!;
    const type = entityTypes.get('wall')!;
    const corners = facets.flatMap((w) => type.handles!(t.app, w.id).filter((h) => h.kind === 'corner').map((h) => h.p));
    expect(corners).toHaveLength(2);
    expect(corners.some((p) => samePoint(p, ch.start))).toBe(true);
    expect(corners.some((p) => samePoint(p, ch.end))).toBe(true);
  });
});

describe('pressing near a wall corner', () => {
  it('starts a marquee from empty space instead of dragging the corner', async () => {
    // Zoomed out (0.5 px per inch), 20 px from the corner and about 18 px outside the left wall:
    // beyond the 12 px Snap Distance, so no wall is under the pointer.
    const t = await editor(0.5);
    run(t, BOX);
    const before = shape(t);
    t.drag(P(-40, 0), P(400, 300));
    expect(shape(t)).toEqual(before);
    // The marquee took the bottom wall (the only wall it contains).
    expect(t.sel()).toContain(`wall:${wallBetween(t, P(0, 240), P(360, 240))!.id}`);
  });

  it('still drags the corner from a press on the wall itself', async () => {
    const t = await editor();
    run(t, BOX);
    t.drag(P(0, 3), P(-24, -24));
    expect(shape(t)).not.toContain(seg(P(0, 0), P(0, 240)));
  });

  it('leaves walls on a locked or hidden layer alone', async () => {
    await import('../../core/ui/layers-window');
    for (const how of ['locked', 'hidden'] as const) {
      const t = await editor();
      run(t, BOX);
      if (how === 'locked') t.app.store.mutateWithoutHistory((d) => (d.layerLocks = { walls: true }));
      else hideLayer(t, 'walls');
      t.editor.invalidate();
      const before = shape(t);
      t.drag(P(0, 3), P(-24, -24));
      expect(shape(t)).toEqual(before);
    }
  });

  it('ignores the end of a locked or hidden wall near a press on a wall that can be edited (the press moves that wall)', async () => {
    await import('../../core/ui/layers-window');
    for (const how of ['locked', 'hidden'] as const) {
      const t = await editor();
      // A railing (on the Railings layer), and 6" off its middle the end of a wall (on the Walls layer) not joined to it.
      run(t, [P(0, 0), P(240, 0)], { open: true, kinds: ['railing'] });
      run(t, [P(120, 6), P(120, 200)], { open: true });
      const rail = wallBetween(t, P(0, 0), P(240, 0))!;
      if (how === 'locked') t.app.store.mutateWithoutHistory((d) => (d.layerLocks = { walls: true }));
      else hideLayer(t, 'walls');
      t.editor.invalidate();
      // The press is on the railing, 5 px from the wall's end and 120 px from the railing's own ends.
      t.drag(P(120, 1), P(120, 49));
      expect(wallBetween(t, P(120, 6), P(120, 200))).toBeDefined();
      const r = t.app.store.wall(rail.id)!;
      expect(r.a.y).toBe(48);
      expect(r.b.y).toBe(48);
    }
  });

  it('carries a locked or hidden wall that shares the dragged corner, so the corner stays joined (Chief: locking does not prevent modification)', async () => {
    await import('../../core/ui/layers-window');
    for (const how of ['locked', 'hidden'] as const) {
      for (const to of [P(384, 0), P(372, -60)]) {
        const t = await editor();
        // A railing (on the Railings layer) cornered with walls (on the Walls layer).
        run(t, BOX, { kinds: ['railing'] });
        expect(t.app.store.rooms(t.app.levelId)).toHaveLength(1);
        if (how === 'locked') t.app.store.mutateWithoutHistory((d) => (d.layerLocks = { walls: true }));
        else hideLayer(t, 'walls');
        t.editor.invalidate();
        const rail = wallBetween(t, P(0, 0), P(360, 0))!;
        select(t, rail);
        t.drag(P(360, 0), to);
        const r = t.app.store.wall(rail.id)!;
        const corner = samePoint(r.a, P(0, 0)) ? r.b : r.a;
        expect(samePoint(corner, P(360, 0))).toBe(false);
        expect(wallBetween(t, corner, P(360, 240))).toBeDefined();
        expect(t.app.store.rooms(t.app.levelId)).toHaveLength(1);
      }
    }
  });
});
