// Editing walls with Select Objects the way Chief does, driven through a real
// PlanEditor: the end handles (Allowed Angles about the far end, never
// collapsing a wall, snapping back to a connected corner), the Move handle
// (perpendicular, snap grid, sticky original position, Ctrl, Alt), the walls
// joined to a moved, nudged or rotated wall extending along their own lines,
// and corner presses (a marquee from empty space; locked and hidden walls
// are left alone).

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { dist, samePoint, type Vec2 } from '../../core/geometry';
import { addWallPieces, type Wall } from '../../core/model';
import { entityTypes, features, layers } from '../../core/registry';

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
