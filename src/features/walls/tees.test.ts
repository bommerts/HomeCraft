// Whole walls at T-junctions (Chief keeps a wall whole where another wall's
// end meets its middle; only Add Break divides it): the walls feature gives
// the same result for a plan split at its T's (as older plans have it:
// addSplitWall) as for the same plan with those walls whole
// (core/tee-fixtures.ts), compared by geometry, never by wall id. Wall
// material regions (cut where walls tee in on their side; a full one fills
// its own stretch of the face, not a wall it was merged into), moving,
// nudging, dragging and turning a wall and the walls teeing into it,
// dragging the end of a wall that tees into another, Fix Wall Connections
// and Add Break. Walls feature only (no wall types): tees-editor.test.ts
// drives the editor with every feature.

import { describe, expect, it } from 'vitest';
import { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, cross, dist, dot, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { addWall, clone, emptyPlan, moveJoint, PlanStore, splitWall, type PlanData, type Wall } from '../../core/model';
import { translateDrag } from '../../core/plan-handles';
import { drawers, entityTypes, propsProviders, tools, type EntityRef, type ToolPointer } from '../../core/registry';
import { addSplitWall, FIXTURES, fixtureApp, ptKey, segKey, wholeForm, type PlanBuilder } from '../../core/tee-fixtures';
import './index';
import { jointDrag, moveWallEnd } from './index';
import { faceTees, REGION_MATERIAL, regionQuadsIn, regionSpans, regionSurface, rectSpan, type WallRegion } from './regions';
import { fixWallConnections } from './tools';

const P = (x: number, y: number): Vec2 => ({ x, y });
const EXT = 6;
const INT = 4.5;

// ---------------------------------------------------------------------------
// Plans

/** A wall material region on the wall piece through `at`, measured from that piece's end a. */
function region(d: PlanData, id: string, at: Vec2, r: Omit<WallRegion, 'id' | 'wallId'>, material: string): void {
  const w = d.walls.find((x) => closestOnSegment(at, x.a, x.b).d < 0.5 && dist(at, x.a) > 1 && dist(at, x.b) > 1);
  if (!w) throw new Error(`No wall at ${at.x},${at.y}`);
  (d.wallRegions ??= []).push({ id, wallId: w.id, ...r });
  d.materials[regionSurface(id)] = material;
}

/**
 * A full region over the whole piece through `at`, stopping at its ends (as
 * Auto Merge will leave it once the pieces are one wall: stopping at the T's
 * they met at; on a piece's own ends the stops go, and it fills on to them).
 */
function fullRegion(d: PlanData, id: string, at: Vec2, side: 'left' | 'right', material: string): void {
  const w = d.walls.find((x) => closestOnSegment(at, x.a, x.b).d < 0.5 && dist(at, x.a) > 1 && dist(at, x.b) > 1)!;
  region(d, id, at, { side, s0: 0, s1: dist(w.a, w.b), y0: 0, y1: w.height, full: true, from: {}, to: {} }, material);
}

/**
 * A 30' x 20' box: a wall at x = 120 tees into its top and bottom walls from
 * inside, a garden wall tees into the top wall at x = 240 from outside, and a
 * slanted wall cuts the bottom right corner (teeing into the bottom and right
 * walls). The top wall (running +x: its left side is inside) carries full
 * regions on each piece on both sides and rectangles across its T's, the
 * bottom wall a full region inside; doors and windows sit near the T's.
 */
function teePlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], EXT, 96);
  addSplitWall(d, L, P(120, 0), P(120, 240), INT, 96);
  addSplitWall(d, L, P(240, 0), P(240, -96), INT, 48);
  addSplitWall(d, L, P(300, 240), P(360, 180), INT, 96);
  const on = (at: Vec2): Wall => d.walls.find((x) => closestOnSegment(at, x.a, x.b).d < 0.5 && dist(at, x.a) > 1 && dist(at, x.b) > 1)!;
  const opening = (id: string, at: Vec2, kind: 'door' | 'window', width: number): void => {
    const w = on(at);
    d.openings.push({ id, wallId: w.id, kind, offset: dist(w.a, at), width, height: kind === 'door' ? 80 : 48, sill: kind === 'door' ? 0 : 36 });
  };
  opening('o1', P(60, 0), 'window', 36);
  opening('o2', P(150, 0), 'door', 32);
  opening('o3', P(300, 0), 'window', 30);
  opening('o4', P(120, 160), 'door', 30);
  opening('o5', P(200, 240), 'window', 36);
  fullRegion(d, 'f1', P(60, 0), 'left', 'm1');
  fullRegion(d, 'f2', P(180, 0), 'left', 'm2');
  fullRegion(d, 'f3', P(300, 0), 'left', 'm3');
  fullRegion(d, 'f4', P(60, 0), 'right', 'm4');
  fullRegion(d, 'f5', P(180, 0), 'right', 'm5');
  fullRegion(d, 'f6', P(200, 240), 'left', 'm6');
  // A rectangle inside across the T at x = 120 (as rectSpan spreads it over the pieces), one outside from the garden wall on.
  region(d, 'r1', P(60, 0), { side: 'left', s0: 90, s1: 120, y0: 0, y1: 40 }, 'm7');
  region(d, 'r2', P(180, 0), { side: 'left', s0: 0, s1: 30, y0: 0, y1: 40 }, 'm7');
  region(d, 'r3', P(300, 0), { side: 'right', s0: 0, s1: 40, y0: 10, y1: 50 }, 'm8');
  return d;
}

/**
 * A 30' x 20' box with a wall at x = 120 teeing into its top and bottom walls
 * from inside: the top wall carries a full region inside on each piece, the
 * bottom wall one outside on its piece left of the T.
 */
function partitionPlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], EXT, 96);
  addSplitWall(d, L, P(120, 0), P(120, 240), INT, 96);
  fullRegion(d, 'f1', P(60, 0), 'left', 'm1');
  fullRegion(d, 'f2', P(240, 0), 'left', 'm2');
  fullRegion(d, 'f3', P(60, 240), 'right', 'm3');
  return d;
}

/** The box with a 45° wall from (100, 20) teeing into its top wall at x = 120, full regions on both sides of the top wall's pieces. */
function slantPlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], EXT, 96);
  addSplitWall(d, L, P(100, 20), P(120, 0), INT, 96);
  fullRegion(d, 'f1', P(60, 0), 'left', 'm1');
  fullRegion(d, 'f2', P(240, 0), 'left', 'm2');
  fullRegion(d, 'f4', P(60, 0), 'right', 'm4');
  fullRegion(d, 'f5', P(240, 0), 'right', 'm5');
  return d;
}

/** The box with a wall from (120, 60) teeing into its top wall at its end b, a full region on each side of it. */
function stemPlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], EXT, 96);
  addSplitWall(d, L, P(120, 60), P(120, 0), INT, 96);
  fullRegion(d, 's1', P(120, 30), 'left', 'm1');
  fullRegion(d, 's2', P(120, 30), 'right', 'm2');
  return d;
}

const PLANS: Record<string, PlanBuilder> = { tee: teePlan, ...FIXTURES };

const built = new Map<PlanBuilder, PlanData>();

/** Both forms of a plan in stores, the walls feature alone (no wall types: thickness stays as drawn); the same ids every time. */
function forms(builder: PlanBuilder): { split: PlanStore; whole: PlanStore } {
  let plan = built.get(builder);
  if (!plan) built.set(builder, (plan = builder()));
  const split = new PlanStore();
  split.load(clone(plan));
  const whole = new PlanStore();
  whole.load(wholeForm(plan));
  return { split, whole };
}

// ---------------------------------------------------------------------------
// Comparing by geometry

type Seg = { a: Vec2; b: Vec2 };
/** Segments by what they are (floor, kind, thickness, material, heights...). */
type Groups = Map<string, Seg[]>;

/** Rounding where a split wall's pieces meet (to 0.001" each) adds up to no more than this. */
const TOL = 0.02;

function push(g: Groups, k: string, s: Seg): void {
  g.set(k, [...(g.get(k) ?? []), s]);
}

/** Two collinear segments that touch or overlap (within TOL) as one, else null. */
function joinTwo(p: Seg, q: Seg): Seg | null {
  const L = dist(p.a, p.b);
  const u = scale(sub(p.b, p.a), 1 / L);
  if ([q.a, q.b].some((x) => Math.abs(cross(u, sub(x, p.a))) > TOL)) return null;
  const t = (x: Vec2): number => dot(sub(x, p.a), u);
  if (Math.min(t(q.a), t(q.b)) > L + TOL || Math.max(t(q.a), t(q.b)) < -TOL) return null;
  const pts = [p.a, p.b, q.a, q.b].sort((m, n) => t(m) - t(n));
  return { a: pts[0], b: pts[3] };
}

/** The runs collinear segments that touch or overlap make. */
function runs(segs: Seg[]): Seg[] {
  const out = segs.filter((s) => dist(s.a, s.b) > TOL);
  for (let i = 0; i < out.length; i++) {
    for (let j = i + 1; j < out.length; j++) {
      const m = joinTwo(out[i], out[j]);
      if (!m) continue;
      out[i] = m;
      out.splice(j, 1);
      j = i;
    }
  }
  return out;
}

const sameSeg = (p: Seg, q: Seg): boolean => (dist(p.a, q.a) < TOL && dist(p.b, q.b) < TOL) || (dist(p.a, q.b) < TOL && dist(p.b, q.a) < TOL);

/** Both forms' groups are the same runs (within TOL); else the difference shows as keys. */
function expectGroups(whole: Groups, split: Groups, label: string): void {
  const keys = (g: Groups): string[] => [...g].flatMap(([k, segs]) => runs(segs).map((s) => `${k} ${segKey(s.a, s.b)}`)).sort();
  const same =
    [...new Set([...whole.keys(), ...split.keys()])].every((k) => {
      const a = runs(whole.get(k) ?? []);
      const b = runs(split.get(k) ?? []);
      return a.length === b.length && a.every((s) => b.some((x) => sameSeg(s, x)));
    });
  if (!same) expect(keys(whole), label).toEqual(keys(split));
}

/** Every drawn wall, by floor, kind and thickness. */
function shapes(s: PlanStore): Groups {
  const g: Groups = new Map();
  for (const w of s.data.walls) if (!w.foundationAuto) push(g, `${s.level(w.levelId)?.name} ${w.kind ?? 'wall'} ${w.thickness}`, w);
  return g;
}

/** Where each door and window is (its center in plan, as a point), by kind and width. */
function openings(s: PlanStore): Groups {
  const g: Groups = new Map();
  for (const o of s.data.openings) {
    const w = s.wall(o.wallId)!;
    const c = add(w.a, scale(norm(sub(w.b, w.a)), o.offset));
    push(g, `${o.kind} ${o.width}`, { a: c, b: add(c, P(0, 0.5)) });
  }
  return g;
}

/** The material of a region. */
const materialOf = (s: PlanStore, r: WallRegion): string => s.data.materials[regionSurface(r.id)] ?? REGION_MATERIAL;

/** The region panels in plan: each panel's run along the wall face, by material and heights. */
function panels(s: PlanStore): Groups {
  const g: Groups = new Map();
  for (const r of s.data.wallRegions ?? []) {
    const w = s.wall(r.wallId);
    if (!w) continue;
    const u = norm(sub(w.b, w.a));
    const off = scale(perp(u), (r.side === 'left' ? 1 : -1) * (w.thickness / 2));
    for (const q of regionQuadsIn(s, r)) {
      const k = `${materialOf(s, r)} ${q.bottom.toFixed(2)}-${q.topA.toFixed(2)}/${q.topB.toFixed(2)}`;
      push(g, k, { a: add(add(w.a, scale(u, q.sa)), off), b: add(add(w.a, scale(u, q.sb)), off) });
    }
  }
  return g;
}

/** The plan lines of the regions (the drawer's), by floor and material. */
function planLines(s: PlanStore): Groups {
  const app = fixtureApp(s);
  const byId = new Map((s.data.wallRegions ?? []).map((r) => [r.id, r]));
  const g: Groups = new Map();
  for (const level of s.data.levels) {
    const db = new DrawingBuilder();
    drawers.get('wall-regions')!.draw(app, db, level, { ghost: false, print: false, zoom: 1 });
    for (const p of db.prims) {
      if (p.k === 'poly' && p.ref?.type === 'wall-region') push(g, `${level.name} ${materialOf(s, byId.get(p.ref.id)!)}`, { a: p.pts[0], b: p.pts[1] });
    }
  }
  return g;
}

/** What each region covers on the wall's centerline, by material (the regions of each form must cover the same, region by region). */
function perRegion(s: PlanStore): Groups {
  const g: Groups = new Map();
  for (const r of s.data.wallRegions ?? []) {
    const w = s.wall(r.wallId);
    if (!w) continue;
    const u = norm(sub(w.b, w.a));
    for (const q of regionQuadsIn(s, r)) push(g, materialOf(s, r), { a: add(w.a, scale(u, q.sa)), b: add(w.a, scale(u, q.sb)) });
  }
  return g;
}

function expectSame(split: PlanStore, whole: PlanStore, label = ''): void {
  expectGroups(shapes(whole), shapes(split), `${label} walls`);
  expectGroups(openings(whole), openings(split), `${label} doors and windows`);
  expectGroups(panels(whole), panels(split), `${label} region panels`);
  expectGroups(perRegion(whole), perRegion(split), `${label} regions`);
}

// ---------------------------------------------------------------------------
// Walls of one form and their counterparts in the other

/** The walls of a store lying along wall w (its pieces in the split form), in order from w's end a. */
function along(s: PlanStore, w: Wall): Wall[] {
  const u = norm(sub(w.b, w.a));
  return s
    .wallsOn(w.levelId)
    .filter((x) => closestOnSegment(x.a, w.a, w.b).d < 0.5 && closestOnSegment(x.b, w.a, w.b).d < 0.5 && dist(x.a, x.b) > 0.5)
    .sort((m, n) => dot(sub(m.a, w.a), u) + dot(sub(m.b, w.a), u) - dot(sub(n.a, w.a), u) - dot(sub(n.b, w.a), u));
}

/** The walls kept whole at T's in the whole form (each with its pieces in the split form). */
function hosts(split: PlanStore, whole: PlanStore): { host: Wall; pieces: Wall[] }[] {
  const out: { host: Wall; pieces: Wall[] }[] = [];
  for (const host of whole.data.walls) {
    if (host.foundationAuto) continue;
    const pieces = along(split, host).filter((x) => x.levelId === host.levelId);
    if (pieces.length > 1) out.push({ host, pieces });
  }
  return out;
}

/** The walls teeing into a whole wall's middle, in the whole form, with their counterparts in the split form. */
function stems(split: PlanStore, whole: PlanStore): { stem: Wall; pieces: Wall[] }[] {
  const out: { stem: Wall; pieces: Wall[] }[] = [];
  const seen = new Set<string>();
  for (const level of whole.data.levels) {
    for (const list of whole.teeStems(level.id).values()) {
      for (const t of list) {
        if (seen.has(t.stemId)) continue;
        seen.add(t.stemId);
        const stem = whole.wall(t.stemId)!;
        out.push({ stem, pieces: along(split, stem) });
      }
    }
  }
  return out;
}

const refs = (ids: string[]): EntityRef[] => ids.map((id) => ({ type: 'wall', id }));

function translate(s: PlanStore, ids: string[], delta: Vec2): void {
  const sel = refs(ids);
  s.commit((d) => {
    for (const r of sel) entityTypes.get('wall')!.translate!(d, r.id, delta, sel);
  });
}

function rotate(s: PlanStore, ids: string[], angle: number, about: Vec2): void {
  s.commit((d) => {
    for (const id of ids) entityTypes.get('wall')!.rotate!(d, id, angle, about);
  });
}

const pointer = (p: Vec2): ToolPointer => ({ p, screen: p, button: 0, shift: false, ctrl: false, alt: false, snap: () => ({ point: p, kind: 'none' }) });

/** Drag a wall's Move handle (one wall), from its middle through `path`. */
function moveHandle(s: PlanStore, id: string, path: Vec2[]): void {
  const app = fixtureApp(s, s.wall(id)!.levelId);
  // Not sticking at its start (within the Snap Distance), so short moves count.
  app.prefs.set('snapObjects', false);
  const w = s.wall(id)!;
  const start = scale(add(w.a, w.b), 0.5);
  const session = entityTypes.get('wall')!.drag!(app, id, start)!;
  s.beginPreview();
  for (const d of path) s.preview(() => session.move(add(start, d), pointer(add(start, d))));
  s.endPreview();
}

/** Drag a selection of walls together (the editor's translateDrag: each step starts again from where the drag began). */
function groupDrag(s: PlanStore, ids: string[], path: Vec2[]): void {
  const base = JSON.stringify({ walls: s.data.walls, openings: s.data.openings, wallRegions: s.data.wallRegions ?? [] });
  const sel = refs(ids);
  s.beginPreview();
  for (const delta of path) {
    s.preview((d) => {
      Object.assign(d, JSON.parse(base));
      for (const r of sel) entityTypes.get('wall')!.translate!(d, r.id, delta, sel);
    });
  }
  s.endPreview();
}

/** Drag the joint at `from` (the end handle of wall `owner`) through `path` (plan points, no snapping). */
function dragJoint(s: PlanStore, levelId: string, from: Vec2, owner: string | undefined, path: Vec2[]): void {
  const app = fixtureApp(s, levelId);
  const session = jointDrag(app, from, owner);
  s.beginPreview();
  for (const p of path) s.preview(() => session.move(p, pointer(p)));
  session.end?.();
  s.endPreview();
}

// ---------------------------------------------------------------------------

describe('wall material regions on walls kept whole at T-junctions', () => {
  it('cover the same parts of the faces in both forms: full regions their own stretch, all of them cut where walls tee in on their side', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split, whole } = forms(builder);
      expectGroups(panels(whole), panels(split), name);
      expectGroups(perRegion(whole), perRegion(split), name);
      expectGroups(planLines(whole), planLines(split), name);
    }
  });

  it('never cover the end of a wall teeing in on their side', () => {
    const { whole } = forms(teePlan);
    const top = whole.wallsOn(whole.data.levels[0].id).find((w) => w.a.y === 0 && w.b.y === 0)!;
    const covered = (side: 'left' | 'right', s: number): boolean =>
      (whole.data.wallRegions ?? []).some((r) => r.wallId === top.id && r.side === side && regionQuadsIn(whole, r).some((q) => q.sa < s && q.sb > s));
    // The wall at x = 120 inside (2 1/4" each side of it), the garden wall at x = 240 outside.
    expect(covered('left', 119)).toBe(false);
    expect(covered('left', 121)).toBe(false);
    expect(covered('left', 117)).toBe(true);
    expect(covered('right', 119)).toBe(true);
    expect(covered('right', 121)).toBe(true);
    expect(covered('right', 239)).toBe(false);
    expect(covered('left', 239)).toBe(true);
    expect(covered('left', 241)).toBe(true);
  });

  it('a full region of a piece fills only its own stretch once the wall is whole (it does not grow over the merged face)', () => {
    const { whole } = forms(teePlan);
    const f4 = whole.data.wallRegions!.find((r) => r.id === 'f4')!;
    const quads = regionQuadsIn(whole, f4);
    expect(Math.max(...quads.map((q) => q.sb))).toBeCloseTo(120, 6);
  });

  it('name the room their part of the wall faces', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split, whole } = forms(builder);
      const labels = (s: PlanStore): string[] => {
        const app = fixtureApp(s);
        return (s.data.wallRegions ?? [])
          .map((r) => {
            const sections = propsProviders
              .all()
              .filter((p) => p.type === 'wall-region')
              .flatMap((p) => [p.sections(app, { type: 'wall-region', id: r.id }) ?? []].flat());
            const field = sections.flatMap((x) => x.fields).find((f) => f.label === 'Wall surface') as { options: { label: string }[] } | undefined;
            return `${materialOf(s, r)} ${r.side} ${field?.options.map((o) => o.label).join(' / ')}`;
          })
          .sort();
      };
      expect(labels(whole), name).toEqual(labels(split));
    }
  });

  it('spread a rectangle drawn across a T over the same face in both forms', () => {
    const { split, whole } = forms(teePlan);
    for (const s of [split, whole]) {
      const top = s.wallsOn(s.data.levels[0].id).find((w) => w.a.y === 0 && w.b.y === 0 && Math.min(w.a.x, w.b.x) < 60)!;
      s.commit((d) => {
        d.wallRegions = [];
        for (const piece of rectSpan(d, d.walls.find((w) => w.id === top.id)!, 'left', P(100, 0), P(260, 0))) {
          (d.wallRegions ??= []).push({ id: `x${piece.s0}`, wallId: piece.wall.id, side: piece.side, s0: piece.s0, s1: piece.s1, y0: 0, y1: 48 });
        }
      });
    }
    expectGroups(panels(whole), panels(split), '');
  });
});

describe('editing walls kept whole at T-junctions gives the same walls, doors, windows and regions as their split pieces', () => {
  it('moving a wall others tee into (its pieces together when split), across and along itself', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      // Not so far that a T lands within 4" of a door or window: core clampOpening pushes those along a piece of a split wall, not along a whole one.
      for (const by of [6, -9]) {
        const { split: s0, whole: w0 } = forms(builder);
        for (const { host } of hosts(s0, w0)) {
          const n = perp(norm(sub(host.b, host.a)));
          const u = norm(sub(host.b, host.a));
          for (const delta of [scale(n, by), add(scale(n, by), scale(u, 30))]) {
            const { split, whole } = forms(builder);
            const pieces = along(split, host).map((x) => x.id);
            translate(whole, [host.id], delta);
            translate(split, pieces, delta);
            expectSame(split, whole, `${name} ${segKey(host.a, host.b)} ${ptKey(delta)}`);
          }
        }
      }
    }
  });

  it('dragging that wall by its Move handle (its pieces together when split)', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split: s0, whole: w0 } = forms(builder);
      for (const { host } of hosts(s0, w0)) {
        const { split, whole } = forms(builder);
        const h = whole.wall(host.id)!;
        const n = perp(norm(sub(h.b, h.a)));
        const path = [scale(n, 5), scale(n, 14), scale(n, 8)];
        const pieces = along(split, h).map((x) => x.id);
        moveHandle(whole, h.id, path);
        groupDrag(split, pieces, path);
        expectSame(split, whole, `${name} ${segKey(h.a, h.b)}`);
      }
    }
  });

  it('moving a wall that tees into another along that wall', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split: s0, whole: w0 } = forms(builder);
      for (const { stem } of stems(s0, w0)) {
        for (const by of [8, -6]) {
          const { split, whole } = forms(builder);
          const st = whole.wall(stem.id)!;
          const delta = scale(perp(norm(sub(st.b, st.a))), by);
          const pieces = along(split, st).map((x) => x.id);
          translate(whole, [st.id], delta);
          translate(split, pieces, delta);
          expectSame(split, whole, `${name} ${segKey(st.a, st.b)} ${by}`);
        }
      }
    }
  });

  it('turning a wall others tee into (its pieces together when split)', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split: s0, whole: w0 } = forms(builder);
      for (const { host } of hosts(s0, w0)) {
        const { split, whole } = forms(builder);
        const h = whole.wall(host.id)!;
        const mid = scale(add(h.a, h.b), 0.5);
        const angle = (4 * Math.PI) / 180;
        const pieces = along(split, h).map((x) => x.id);
        rotate(whole, [h.id], angle, mid);
        rotate(split, pieces, angle, mid);
        expectSame(split, whole, `${name} ${segKey(h.a, h.b)}`);
      }
    }
  });

  it('turning a wall that tees into another', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split: s0, whole: w0 } = forms(builder);
      for (const { stem } of stems(s0, w0)) {
        const { split, whole } = forms(builder);
        const st = whole.wall(stem.id)!;
        const mid = scale(add(st.a, st.b), 0.5);
        const angle = (-3 * Math.PI) / 180;
        const pieces = along(split, st).map((x) => x.id);
        rotate(whole, [st.id], angle, mid);
        rotate(split, pieces, angle, mid);
        expectSame(split, whole, `${name} ${segKey(st.a, st.b)}`);
      }
    }
  });

  it('dragging the end of a wall that tees into another slides it along that wall (only that end moves)', () => {
    for (const [name, builder] of Object.entries(PLANS)) {
      const { split: s0, whole: w0 } = forms(builder);
      for (const level of w0.data.levels) {
        for (const [hostId, list] of w0.teeStems(level.id)) {
          for (const t of list) {
            // A wall that others tee into in turn (a T on a T) turns whole about its far end; split, only its piece
            // at the T does: no counterpart.
            if (along(s0, w0.wall(t.stemId)!).length > 1) continue;
            const host = w0.wall(hostId)!;
            const u = norm(sub(host.b, host.a));
            for (const by of [14, -9]) {
              const { split, whole } = forms(builder);
              const to = add(t.p, scale(u, by));
              const path = [add(t.p, scale(u, by / 2)), to, add(to, scale(perp(u), 3))];
              const stemPiece = along(split, w0.wall(t.stemId)!).find((x) => dist(x.a, t.p) < 0.5 || dist(x.b, t.p) < 0.5)!;
              dragJoint(whole, level.id, t.p, t.stemId, path);
              dragJoint(split, level.id, t.p, stemPiece.id, path);
              expectSame(split, whole, `${name} ${ptKey(t.p)} ${by}`);
            }
          }
        }
      }
    }
  });

  it('dragging that end from a press on the wall it tees into, near the T', () => {
    const w0 = forms(teePlan).whole;
    const level = w0.data.levels[0].id;
    for (const [hostId, list] of w0.teeStems(level)) {
      for (const t of list) {
        const { split, whole } = forms(teePlan);
        const host = whole.wall(hostId)!;
        const u = norm(sub(host.b, host.a));
        const path = [add(t.p, add(scale(u, 10), scale(perp(u), 8))), add(t.p, add(scale(u, 20), scale(perp(u), 16)))];
        const piece = split.wallsOn(level).find((x) => (dist(x.a, t.p) < 0.5 || dist(x.b, t.p) < 0.5) && closestOnSegment(x.a, host.a, host.b).d < 0.5 && closestOnSegment(x.b, host.a, host.b).d < 0.5)!;
        dragJoint(whole, level, t.p, hostId, path);
        dragJoint(split, level, t.p, piece.id, path);
        expectSame(split, whole, ptKey(t.p));
      }
    }
  });

  it('Add Break divides a whole wall like the piece there, keeping its regions where they were', () => {
    for (const x of [60, 100, 200, 330]) {
      const { split, whole } = forms(teePlan);
      for (const s of [split, whole]) {
        s.commit((d) => {
          const w = d.walls.find((q) => q.a.y === 0 && q.b.y === 0 && Math.min(q.a.x, q.b.x) < x && Math.max(q.a.x, q.b.x) > x)!;
          splitWall(d, w, P(x, 0));
        });
      }
      expectSame(split, whole);
    }
  });

  it('Fix Wall Connections joins a wall stopping short of a whole wall, or of a T on it, the same way', () => {
    // Inside short of the top wall's middle, and short of where the garden wall tees into it from outside.
    for (const [x, gap] of [
      [180, 4],
      [60, 3],
      [240, 5],
    ]) {
      const build = (): PlanData => {
        const d = teePlan();
        addSplitWall(d, d.levels[0].id, P(x, 100), P(x, gap), INT, 96);
        return d;
      };
      const { split, whole } = forms(build);
      for (const s of [split, whole]) s.commit((d) => void fixWallConnections(d, d.levels[0].id));
      expectSame(split, whole, `${x}`);
    }
  });

  it('Fix Wall Connections leaves the doors, windows and regions of a wall it stretches where they are', () => {
    // A wall outside the box stopping 4" short of its right wall, with a wall teeing into it and a door and a region beyond.
    const build = (): PlanData => {
      const d = teePlan();
      const L = d.levels[0].id;
      addSplitWall(d, L, P(364, 100), P(600, 100), INT, 96);
      addSplitWall(d, L, P(480, 100), P(480, 200), INT, 96);
      const w = d.walls.find((x) => x.a.y === 100 && x.b.y === 100 && Math.min(x.a.x, x.b.x) >= 480)!;
      d.openings.push({ id: 'o9', wallId: w.id, kind: 'door', offset: dist(w.a, P(540, 100)), width: 30, height: 80, sill: 0 });
      region(d, 'r9', P(540, 100), { side: 'left', s0: dist(w.a, P(500, 100)), s1: dist(w.a, P(580, 100)), y0: 0, y1: 40 }, 'm9');
      return d;
    };
    const { split, whole } = forms(build);
    const before = openings(whole);
    for (const s of [split, whole]) s.commit((d) => void fixWallConnections(d, d.levels[0].id));
    expect(whole.wallsOn(whole.data.levels[0].id).some((w) => w.a.x === 360 && w.a.y === 100)).toBe(true);
    expectSame(split, whole);
    expectGroups(openings(whole), before, 'doors and windows stay');
  });

  it('keeps regions where they are when the walls they are on stretch to follow a moved wall', () => {
    // The right wall of the box moves out: the top and bottom walls stretch at their end b / a.
    const { split, whole } = forms(teePlan);
    const before = perRegion(whole);
    const right = whole.wallsOn(whole.data.levels[0].id).find((w) => w.a.x === 360 && w.b.x === 360)!;
    const pieces = along(split, right).map((x) => x.id);
    translate(whole, [right.id], P(24, 0));
    translate(split, pieces, P(24, 0));
    expectSame(split, whole);
    // The bottom wall runs from x = 360: its region is measured from the end that moved, and stays where it was.
    expectGroups(new Map([['m6', perRegion(whole).get('m6')!]]), new Map([['m6', before.get('m6')!]]), 'm6');
  });

  it('full regions on a wall others tee into end where the T is, however far it slides', () => {
    // The wall at x = 120 moved 130" right or 100" left: the T slides past the middle of the face beside it.
    for (const by of [130, -100]) {
      const { split, whole } = forms(partitionPlan);
      const stem = whole.wallsOn(whole.data.levels[0].id).find((w) => w.a.x === 120 && w.b.x === 120)!;
      const pieces = along(split, stem).map((x) => x.id);
      translate(whole, [stem.id], P(by, 0));
      translate(split, pieces, P(by, 0));
      expectSame(split, whole, `${by}`);
      const m1 = perRegion(whole).get('m1')!;
      expect(Math.max(...m1.map((x) => Math.max(x.a.x, x.b.x))), `${by}`).toBeCloseTo(120 + by - INT / 2, 3);
    }
    // Its end dragged along the top wall.
    for (const to of [P(250, 0), P(15, 0)]) {
      const { split, whole } = forms(partitionPlan);
      const level = whole.data.levels[0].id;
      const stem = whole.wallsOn(level).find((w) => w.a.x === 120 && w.b.x === 120)!;
      const piece = split.wallsOn(level).find((w) => w.a.x === 120 && w.b.x === 120 && Math.min(w.a.y, w.b.y) === 0)!;
      dragJoint(whole, level, P(120, 0), stem.id, [P((120 + to.x) / 2, 0), to]);
      dragJoint(split, level, P(120, 0), piece.id, [P((120 + to.x) / 2, 0), to]);
      expectSame(split, whole, ptKey(to));
    }
    // A slanted wall teeing in slides along its own line as the wall it meets moves out: its T 130" along.
    const { split, whole } = forms(slantPlan);
    const top = whole.wallsOn(whole.data.levels[0].id).find((w) => w.a.y === 0 && w.b.y === 0)!;
    const pieces = along(split, top).map((x) => x.id);
    translate(whole, [top.id], P(0, -130));
    translate(split, pieces, P(0, -130));
    expectSame(split, whole);
    expect(whole.wallsOn(whole.data.levels[0].id).some((w) => dist(w.a, P(100, 20)) < 0.01 && dist(w.b, P(250, -130)) < 0.01)).toBe(true);
  });

  it('full regions stay where they were when the wall teeing in between them is deleted, or turns', () => {
    const { split, whole } = forms(partitionPlan);
    for (const s of [split, whole]) s.commit((d) => void (d.walls = d.walls.filter((w) => !(w.a.x === 120 && w.b.x === 120))));
    expectSame(split, whole);
    // They meet where the T was (the face is no longer cut there).
    const m = perRegion(whole);
    expect(Math.max(...m.get('m1')!.flatMap((x) => [x.a.x, x.b.x]))).toBeCloseTo(120, 6);
    expect(Math.min(...m.get('m2')!.flatMap((x) => [x.a.x, x.b.x]))).toBeCloseTo(120, 6);
    // The top wall turned 25° about its middle: the T slides 6" along it.
    const turned = forms(partitionPlan);
    const top = turned.whole.wallsOn(turned.whole.data.levels[0].id).find((w) => w.a.y === 0 && w.b.y === 0)!;
    const pieces = along(turned.split, top).map((x) => x.id);
    rotate(turned.whole, [top.id], (25 * Math.PI) / 180, P(180, 0));
    rotate(turned.split, pieces, (25 * Math.PI) / 180, P(180, 0));
    expectSame(turned.split, turned.whole);
  });

  it('a click with the tool fills the surface between the T\'s on that side, which stays between them as they move', () => {
    const { whole } = forms(partitionPlan);
    const level = whole.data.levels[0].id;
    const app = fixtureApp(whole, level);
    whole.commit((d) => void (d.wallRegions = []));
    const click = (p: Vec2): void => tools.get('wall-material-region')!.pointerDown!(app, { ...pointer(p), screen: p });
    click(P(60, 1));
    click(P(200, 1));
    // Again on the first surface: it has one already.
    click(P(30, 1));
    const covers = (): string[] => (whole.data.wallRegions ?? []).map((r) => regionSpans(whole.wall(r.wallId)!, r, whole.outline(r.wallId), faceTees(whole, whole.wall(r.wallId)!)).map(([a, b]) => `${a.toFixed(2)}-${b.toFixed(2)}`).join(' '));
    expect(covers()).toEqual(['3.00-117.75', '122.25-357.00']);
    const stem = whole.wallsOn(level).find((w) => w.a.x === 120 && w.b.x === 120)!;
    translate(whole, [stem.id], P(130, 0));
    expect(covers()).toEqual(['3.00-247.75', '252.25-357.00']);
    // Unticking Fill makes a rectangle over what it covered; ticking it again fills the surface around it.
    const fill = (id: string, on: boolean): void => {
      const sections = propsProviders.all().filter((p) => p.type === 'wall-region').flatMap((p) => [p.sections(app, { type: 'wall-region', id }) ?? []].flat());
      const field = sections.flatMap((x) => x.fields).find((f) => f.label?.startsWith('Fill the wall surface')) as { set: (v: boolean) => void };
      field.set(on);
    };
    const first = whole.data.wallRegions![0].id;
    fill(first, false);
    expect(whole.data.wallRegions![0]).toMatchObject({ s0: 3, s1: 247.75 });
    expect(whole.data.wallRegions![0].full).toBeUndefined();
    fill(first, true);
    expect(covers()).toEqual(['3.00-247.75', '252.25-357.00']);
    expect(whole.data.wallRegions![0].to?.stem).toBe(stem.id);
  });

  it('a full region on a wall teeing in still covers it when the wall it tees into moves away (its end b slides)', () => {
    const { split, whole } = forms(stemPlan);
    const top = whole.wallsOn(whole.data.levels[0].id).find((w) => w.a.y === 0 && w.b.y === 0)!;
    const pieces = along(split, top).map((x) => x.id);
    translate(whole, [top.id], P(0, -70));
    translate(split, pieces, P(0, -70));
    expectSame(split, whole);
    const s1 = perRegion(whole).get('m1')!;
    expect(s1.reduce((t, x) => t + dist(x.a, x.b), 0)).toBeGreaterThan(120);
  });

  it('a full region covers its wall face after the wall is resized without moving its regions (a typed dimension: moveJoint)', () => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    addWall(d, L, P(120, 60), P(120, 120), INT, 96);
    const w = d.walls[0];
    d.wallRegions = [{ id: 'r', wallId: w.id, side: 'left', s0: 0, s1: 60, y0: 0, y1: 96, full: true }];
    const s = new PlanStore();
    s.load(d);
    s.commit((dd) => moveJoint(dd, L, P(120, 120), P(120, 200)));
    const covered = regionQuadsIn(s, s.data.wallRegions![0]).reduce((t, q) => Math.max(t, q.sb), 0);
    expect(covered).toBeGreaterThan(139);
  });

  it('dragging the pieces of a split wall moves them even when the drag starts along the wall', () => {
    const { split, whole } = forms(teePlan);
    const level = whole.data.levels[0].id;
    const top = whole.wallsOn(level).find((w) => w.a.y === 0 && w.b.y === 0)!;
    for (const [s, ids] of [
      [split, along(split, top).map((x) => x.id)],
      [whole, [top.id]],
    ] as const) {
      const app = fixtureApp(s, level);
      s.beginPreview();
      const drag = translateDrag(app, refs([...ids]), P(180, 0));
      for (const p of [P(192, 0), P(192, 12), P(192, 24)]) s.preview(() => drag.move(p, pointer(p)));
      s.endPreview();
    }
    expectSame(split, whole);
    expect(split.wallsOn(level).filter((w) => w.a.y === 24 && w.b.y === 24).length).toBe(3);
  });

  it('keeps regions where they are when a corner moves (a typed length about Lock End, moveWallEnd)', () => {
    // The top wall grows at its end a: the rectangle on it stays, the full regions reaching that end still do.
    const { split, whole } = forms(teePlan);
    const before = perRegion(whole);
    for (const s of [split, whole]) s.commit((d) => moveWallEnd(d, d.levels[0].id, P(0, 0), P(-24, 0)));
    expectSame(split, whole);
    expectGroups(new Map([['m7', perRegion(whole).get('m7')!]]), new Map([['m7', before.get('m7')!]]), 'm7');
    expect(Math.min(...perRegion(whole).get('m1')!.map((x) => Math.min(x.a.x, x.b.x)))).toBeLessThan(-20);
  });
});
