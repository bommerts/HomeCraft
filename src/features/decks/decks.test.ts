import { describe, expect, it } from 'vitest';
import { dist, polygonArea } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import '../rooms/index';
import '../foundations/index';
import './index';
import { attachedEdges, deckContextOf, wallFaces } from './context';
import { deckEstimate, stockFeet } from './estimate';
import { deckLayout, layBoards, scanIntervals } from './layout';
import { normalizeDeck, resolve, type Deck } from './model';

const rect = (x0: number, y0: number, x1: number, y1: number) => [
  { x: x0, y: y0 },
  { x: x1, y: y0 },
  { x: x1, y: y1 },
  { x: x0, y: y1 },
];

/** A 20' x 16' house with a 16' x 12' deck on its bottom (y = 192 + 3) face. */
function houseWithDeck(extra: Partial<Deck> = {}): PlanData {
  const d = emptyPlan();
  const box = rect(0, 0, 240, 192);
  for (let i = 0; i < 4; i++) addWall(d, 'L1', box[i], box[(i + 1) % 4], 6, 96);
  const deck: Deck = { id: 'dk1', levelId: 'L1', kind: 'deck', pts: rect(24, 195, 216, 339), ...extra };
  normalizeDeck(deck);
  d.decks = [deck];
  return d;
}

function load(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(JSON.parse(JSON.stringify(d)));
  return s;
}

describe('decking boards', () => {
  it('counts boards across the deck (5 1/2" boards, 1/4" gaps)', () => {
    // 144" deep: 25 boards at 5 3/4" fill 143 3/4"; the 1/4" left over is not a board.
    const { boards, length } = layBoards(rect(0, 0, 192, 144), { x: 1, y: 0 }, 5.5, 0.25);
    expect(boards).toHaveLength(25);
    expect(length).toBeCloseTo(25 * 192, 6);
  });

  it('rips the last board when it is wide enough', () => {
    const { boards } = layBoards(rect(0, 0, 100, 60), { x: 1, y: 0 }, 5.5, 0.25);
    // 10 full boards use 57.5"; the 11th is ripped to 2 1/2".
    expect(boards).toHaveLength(11);
    const last = boards[10];
    expect(dist(last[1], last[2])).toBeCloseTo(2.5, 6);
  });

  it('follows angled edges and concave outlines', () => {
    const L = [
      { x: 0, y: 0 },
      { x: 120, y: 0 },
      { x: 120, y: 60 },
      { x: 60, y: 60 },
      { x: 60, y: 120 },
      { x: 0, y: 120 },
    ];
    const { boards } = layBoards(L, { x: 0, y: 1 }, 5.5, 0.25);
    const area = boards.reduce((s, q) => s + Math.abs(polygonArea(q)), 0);
    // About 5.5/5.75 of the L's 10800 sq in is board (the rest is gaps).
    expect(area / 10800).toBeGreaterThan(0.9);
    expect(area / 10800).toBeLessThan(0.97);
    expect(scanIntervals(L, { x: 1, y: 0 }, { x: 0, y: 1 }, 30)).toEqual([[0, 120]]);
  });
});

describe('deck layout', () => {
  it('finds the edge against the house and runs the boards along it', () => {
    const d = houseWithDeck();
    const deck = d.decks![0];
    const attached = attachedEdges(deck.pts, wallFaces(d, 'L1'));
    expect(attached.filter(Boolean)).toHaveLength(1);
    const { layout } = deckContextOf(d, deck);
    expect(Math.abs(layout.u.x)).toBeCloseTo(1, 6);
    // Railings on the three open edges only, a ledger on the house.
    expect(layout.ledgers).toHaveLength(1);
    expect(layout.rims).toHaveLength(3);
    expect(layout.railRuns).toHaveLength(3);
  });

  it('frames a step-down deck: joists at 16", a beam near the outer edge, posts to grade', () => {
    const store = load(houseWithDeck());
    const deck = store.data.decks![0];
    const { r, layout } = deckContextOf(store.data, deck);
    expect(r.rel).toBe(-7.5);
    expect(layout.top).toBe(-7.5);
    // Grade from the crawlspace foundation the plan got on load.
    expect(layout.grade).toBe(-19.5);
    // 192" wide framing (189" between the rims): joists every 16".
    expect(layout.joists.length).toBe(11);
    expect(layout.beams.length).toBeGreaterThanOrEqual(1);
    expect(layout.footings.length).toBeGreaterThanOrEqual(3);
    // Only 12" above grade: the beam sits flush with the joists.
    expect(layout.beamTop).toBe(layout.joistTop);
  });

  it('adds steps down to grade with risers no taller than 7 3/4"', () => {
    const d = houseWithDeck({ height: -1, steps: { edge: 2, width: 48, at: 0.5 } });
    const store = load(d);
    const { layout } = deckContextOf(store.data, store.data.decks![0]);
    const st = layout.steps!;
    expect(st).toBeTruthy();
    // 18 1/2" above grade: three risers of 6 1/6".
    expect(st.risers).toBe(3);
    expect(st.rise).toBeCloseTo(18.5 / 3, 6);
    expect(st.treads).toHaveLength(4);
    // The step edge's railing is split around the opening.
    expect(layout.railRuns).toHaveLength(4);
  });

  it('keeps the step edge when an outline is reversed', () => {
    const deck: Deck = { id: 'x', levelId: 'L1', kind: 'deck', pts: rect(0, 0, 100, 50).reverse(), steps: { edge: 0, width: 36, at: 0.25 } };
    const edge0 = [deck.pts[0], deck.pts[1]];
    normalizeDeck(deck);
    expect(polygonArea(deck.pts)).toBeGreaterThan(0);
    const e = deck.steps!.edge;
    const a = deck.pts[e];
    const b = deck.pts[(e + 1) % 4];
    expect([a, b]).toEqual([edge0[1], edge0[0]]);
    expect(deck.steps!.at).toBeCloseTo(0.75, 6);
  });

  it('puts a patio at grade with no framing or railing', () => {
    const store = load(houseWithDeck({ kind: 'patio' }));
    const deck = store.data.decks![0];
    const level = store.data.levels.find((l) => l.id === 'L1')!;
    const r = resolve(deck, level.elevation, -19.5);
    expect(r.rel).toBe(-19.5);
    const { layout } = deckContextOf(store.data, deck);
    expect(layout.boards).toHaveLength(0);
    expect(layout.railRuns).toHaveLength(0);
    expect(layout.top).toBe(-19.5);
  });

  it('handles a freestanding deck with beams at both ends', () => {
    const layout = deckLayout({
      outline: rect(0, 0, 144, 240),
      attached: [false, false, false, false],
      levelElevation: 0,
      grade: -60,
      deck: resolve({ id: 'f', levelId: 'L1', kind: 'deck', pts: rect(0, 0, 144, 240) }, 0, -60),
      boardAngle: null,
    });
    // Boards along the longest edge (240"), joists across, beams under the joists at both ends.
    expect(Math.abs(layout.u.y)).toBeCloseTo(1, 6);
    expect(layout.beams.length).toBeGreaterThanOrEqual(2);
    expect(layout.beamTop).toBe(layout.joistBottom);
    expect(layout.posts.length).toBe(layout.footings.length);
    expect(layout.railRuns).toHaveLength(4);
  });
});

describe('planking and support options (Room Specification > Deck, Deck Support)', () => {
  const free = (extra: Partial<Deck> = {}, attached = [false, false, false, false], grade = -60) =>
    deckLayout({
      outline: rect(0, 0, 240, 144),
      attached,
      levelElevation: 0,
      grade,
      deck: resolve({ id: 'f', levelId: 'L1', kind: 'deck', pts: rect(0, 0, 240, 144), ...extra }, 0, grade),
      boardAngle: 0,
    });

  it('frames the field with border planks, mitred at the corners', () => {
    const plain = free();
    expect(plain.borders).toHaveLength(0);
    const one = free({ borderPlanks: 1 });
    // One plank per edge.
    expect(one.borders).toHaveLength(4);
    // The field shrinks by one plank and gap (5 3/4") on every side.
    const ys = one.boards.flatMap((q) => q.map((p) => p.y));
    expect(Math.min(...ys)).toBeCloseTo(5.75, 6);
    const xs = one.boards.flatMap((q) => q.map((p) => p.x));
    expect(Math.min(...xs)).toBeCloseTo(5.75, 6);
    expect(Math.max(...xs)).toBeCloseTo(240 - 5.75, 6);
    // Mitred: the top border runs corner to corner on the outside and is shorter inside by a plank width at each end.
    const top = one.borders.find((q) => Math.abs(q[0].y) < 1e-6 && Math.abs(q[1].y) < 1e-6)!;
    expect(dist(top[0], top[1])).toBeCloseTo(240, 6);
    expect(dist(top[3], top[2])).toBeCloseTo(240 - 2 * 5.5, 6);
    expect(one.boardLength).toBeGreaterThan(plain.boardLength - 300);
    expect(free({ borderPlanks: 2 }).borders).toHaveLength(8);
  });

  it('leaves the border off the house wall unless asked', () => {
    const against = [true, false, false, false];
    expect(free({ borderPlanks: 1 }, against).borders).toHaveLength(3);
    expect(free({ borderPlanks: 1, noBorderAgainstWalls: false }, against).borders).toHaveLength(4);
  });

  it('butt-joints planks longer than the maximum over the joists, staggered', () => {
    const lay = free({ maxPlankLength: 96 });
    expect(lay.joints.length).toBeGreaterThan(0);
    const pieces = lay.boards.map((q) => Math.max(dist(q[0], q[1]), dist(q[3], q[2])));
    expect(Math.max(...pieces)).toBeLessThanOrEqual(96 + 1e-6);
    // Joints sit on joist lines (16" o.c. from the framing edge at x = 1.5).
    for (const j of lay.joints) expect(((j.a.x - 1.5) / 16) % 1).toBeCloseTo(0, 6);
    // Neighbouring rows don't share a joint position.
    const rows = new Map<number, number[]>();
    for (const j of lay.joints) rows.set(Math.round(j.a.y * 100), [...(rows.get(Math.round(j.a.y * 100)) ?? []), j.a.x]);
    const keys = [...rows.keys()].sort((a, b) => a - b);
    expect(keys.length).toBeGreaterThan(2);
    expect(rows.get(keys[0])![0]).not.toBeCloseTo(rows.get(keys[1])![0], 3);
    // Same total length as uncut planks (less the 1/8" joint gaps).
    expect(lay.boardLength).toBeCloseTo(free().boardLength, 0);
  });

  it('sizes beams and posts and places beams with or under the joists', () => {
    const under = free({ beamSize: '2x12', beamPlies: 3, postSize: '4x4' });
    expect(under.beamWidth).toBe(4.5);
    expect(under.postSize).toBe(3.5);
    expect(under.beamTop).toBe(under.joistBottom);
    expect(under.beamTop - under.beamBottom).toBe(11.25);
    const level = free({ beamPosition: 'with' });
    expect(level.beamTop).toBe(level.joistTop);
    // Offset from the deck edge: the outer beams move in.
    const near = free({ beamEdgeOffset: 0 });
    const far = free({ beamEdgeOffset: 24 });
    const minY = (l: typeof near): number => Math.min(...l.beams.map((b) => b.a.y));
    expect(minY(far) - minY(near)).toBeCloseTo(24, 6);
  });
});

describe('decks in the plan', () => {
  it('survives save/load and drops decks whose floor is deleted', () => {
    const store = load(houseWithDeck());
    const again = load(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.decks).toEqual(store.data.decks);
    store.commit((d) => d.levels.push({ id: 'L2', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 }));
    store.commit((d) => d.decks!.push({ ...d.decks![0], id: 'dk2', levelId: 'L2' }));
    expect(store.data.decks).toHaveLength(2);
    store.commit((d) => (d.levels = d.levels.filter((l) => l.id !== 'L2')));
    expect(store.data.decks).toHaveLength(1);
  });

  it('estimates decking, joists, posts, footings and railing', () => {
    const store = load(houseWithDeck());
    const lines = deckEstimate(store.data);
    const qty = (prefix: string): number => lines.filter((l) => l.code.startsWith(prefix)).reduce((s, l) => s + l.qty, 0);
    expect(qty('decking-')).toBeGreaterThan(400);
    expect(qty('joist-pt-')).toBe(11);
    expect(qty('footing-deck')).toBeGreaterThanOrEqual(3);
    expect(qty('railing-')).toBeGreaterThan(30);
    expect(qty('ledger-pt-')).toBe(16);
    expect(stockFeet(140)).toBe(12);
    expect(stockFeet(30)).toBe(8);
  });
});
