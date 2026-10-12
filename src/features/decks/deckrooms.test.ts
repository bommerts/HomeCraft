import { describe, expect, it } from 'vitest';
import { pointInPolygon, polygonArea } from '../../core/geometry';
import { addWall, addWallPieces, emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import '../walls/index';
import '../rooms/index';
import '../foundations/index';
import '../roofs/index';
import './index';
import { roomCeilingHeight } from '../rooms/index';
import { generateRoofPlanes } from '../roofs/generate';
import { classifyRooms } from '../foundations/generate';
import { deckEstimate } from './estimate';
import { DECK_RAILING } from './model';
import { addDeckRoom, houseCenter, houseOffsets, stepsEdge } from './roomtool';
import { offsetOutline, platformsOn, railContext, railPosts, resolveRail, typeDeckRooms } from './rooms';
import type { App } from '../../core/app';

const rect = (x0: number, y0: number, x1: number, y1: number) => [
  { x: x0, y: y0 },
  { x: x1, y: y0 },
  { x: x1, y: y1 },
  { x: x0, y: y1 },
];

/** A 20' x 16' house (6" walls, Floor 1 at 0) with a crawlspace foundation once loaded. */
function house(): PlanData {
  const d = emptyPlan();
  const box = rect(0, 0, 240, 192);
  for (let i = 0; i < 4; i++) addWall(d, 'L1', box[i], box[(i + 1) % 4], 6, 96);
  return d;
}

function load(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(JSON.parse(JSON.stringify(d)));
  return s;
}

const deckRailings = (d: PlanData): Wall[] => d.walls.filter((w) => w.kind === DECK_RAILING);

describe('deck outlines', () => {
  it('offsets edges in and out, with a jog between parallel edges', () => {
    // A square whose bottom edge is split in two collinear pieces with different offsets.
    const poly = [
      { x: 0, y: 0 },
      { x: 50, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 100 },
      { x: 0, y: 100 },
    ];
    // Counter-clockwise in x/y algebra means inward is the left of each edge.
    const ccw = polygonArea(poly) > 0 ? poly : [...poly].reverse();
    const { pts, src } = offsetOutline(ccw, ccw.map((_, i) => (i === 0 ? 3 : -2)));
    expect(src.filter((s) => s === -1)).toHaveLength(1);
    expect(pts.length).toBe(ccw.length + 1);
    expect(polygonArea(pts)).toBeGreaterThan(0);
  });

  it('moves edges drawn against the house onto its walls', () => {
    const d = house();
    // A deck drawn against the bottom wall's outer face (y = 195).
    // rect() runs counter-clockwise in x/y algebra (positive area), as the tools store outlines.
    const offs = houseOffsets(rect(24, 195, 216, 339), d.walls);
    // Only the edge along the house moves (outward by half the wall).
    expect(offs.filter((o) => o !== 0)).toEqual([-3]);
  });

  it('puts steps on the open edge facing away from the house', () => {
    const ccw = rect(24, 192, 216, 288);
    const attached = ccw.map((p, i) => Math.abs(p.y - 192) < 0.1 && Math.abs(ccw[(i + 1) % 4].y - 192) < 0.1);
    const i = stepsEdge(ccw, attached, 48)!;
    const a = ccw[i];
    const b = ccw[(i + 1) % 4];
    expect(a.y).toBe(288);
    expect(b.y).toBe(288);
  });

  it('turns the steps of a free-standing deck away from the house', () => {
    // 100" below the house (bounds 0..240 x 0..192), its long edges equal: the far one gets the steps.
    const ccw = rect(24, 292, 216, 388);
    const none = ccw.map(() => false);
    const i = stepsEdge(ccw, none, 48, houseCenter(house().walls))!;
    expect(ccw[i].y).toBe(388);
    expect(ccw[(i + 1) % 4].y).toBe(388);
  });
});

describe('Deck Railing and Deck rooms', () => {
  it('types a room enclosed by Deck Railing as a Deck and builds its platform', () => {
    const store = load(house());
    store.commit((d) => {
      const pts = [
        { x: 48, y: 192 },
        { x: 48, y: 312 },
        { x: 192, y: 312 },
        { x: 192, y: 192 },
      ];
      for (let i = 0; i + 1 < pts.length; i++) addWallPieces(d, 'L1', pts[i], pts[i + 1], 3.5, 36, { kind: DECK_RAILING });
    });
    const deck = store.rooms('L1').find((r) => r.tag?.type === 'deck');
    expect(deck).toBeTruthy();
    const [p] = platformsOn(store, 'L1');
    expect(p.kind).toBe('deck');
    // One step down from the floor, a ledger along the house, planking to the railings' outer faces.
    expect(p.top).toBe(-7.5);
    expect(p.layout.ledgers.length).toBe(1);
    const xs = p.layout.outline.map((q) => q.x);
    expect(Math.min(...xs)).toBeCloseTo(48 - 1.75, 6);
    expect(Math.max(...xs)).toBeCloseTo(192 + 1.75, 6);
    const ys = p.layout.outline.map((q) => q.y);
    expect(Math.min(...ys)).toBeCloseTo(195, 6);
    expect(Math.max(...ys)).toBeCloseTo(312 + 1.75, 6);
    expect(p.layout.joists.length).toBeGreaterThan(5);
    // The user's own room type is never changed.
    store.commit((d) => (d.roomTags.find((t) => t.id === deck!.tag!.id)!.type = 'balcony'));
    typeDeckRooms(store.data);
    expect(store.data.roomTags.find((t) => t.id === deck!.tag!.id)!.type).toBe('balcony');
    expect(platformsOn(store, 'L1')).toHaveLength(0);
  });

  it('makes a Deck room from a drawn outline, with steps and railings on its open edges', () => {
    const store = load(house());
    let tagId: string | null = null;
    store.commit((d) => {
      tagId = addDeckRoom(d, 'L1', 'deck', rect(24, 195, 216, 339), { steps: true });
    });
    expect(tagId).toBeTruthy();
    const room = store.rooms('L1').find((r) => r.tag?.id === tagId);
    expect(room?.tag?.type).toBe('deck');
    const rails = deckRailings(store.data);
    // Nothing along the house; three open edges, one split around a steps segment.
    expect(rails.every((w) => w.a.y > 191 && w.b.y > 191)).toBe(true);
    expect(rails.some((w) => Math.abs(w.a.y - 192) < 0.01 && Math.abs(w.b.y - 192) < 0.01)).toBe(false);
    const steps = rails.filter((w) => w.deckRail?.edge === 'steps');
    expect(steps).toHaveLength(1);
    const [p] = platformsOn(store, 'L1');
    const st = p.steps.get(steps[0].id)!;
    // 12" above grade (crawlspace grade -19 1/2"): two risers.
    expect(st.risers).toBe(2);
    expect(st.width).toBeGreaterThan(40);
    // Railing posts at the corners are built once.
    const owners = new Map<string, number>();
    for (const w of rails) {
      const c = railContext(store, w);
      for (const post of railPosts(store, w, c).own) {
        const k = `${Math.round(post.p.x)},${Math.round(post.p.y)}`;
        owners.set(k, (owners.get(k) ?? 0) + 1);
      }
    }
    expect([...owners.values()].every((n) => n === 1)).toBe(true);
  });

  it('makes a Porch with posts to a beam, no railing low down, and no foundation walls under it', () => {
    const store = load(house());
    let tagId: string | null = null;
    store.commit((d) => {
      tagId = addDeckRoom(d, 'L1', 'porch', rect(24, 195, 216, 291));
    });
    const [p] = platformsOn(store, 'L1');
    expect(p.kind).toBe('porch');
    expect(p.tagId).toBe(tagId);
    // The Porch room type's floor is concrete: a slab porch one inch down.
    expect(p.slab).toBe(true);
    expect(p.top).toBe(-1);
    const rails = deckRailings(store.data);
    expect(rails.every((w) => resolveRail(w, true).postToBeam)).toBe(true);
    expect(rails.filter((w) => w.deckRail?.edge !== 'steps').every((w) => w.deckRail?.edge === 'open')).toBe(true);
    // Foundations: the porch is not house; the wall between them is an exterior foundation line.
    const sides = classifyRooms(store.data, 'L1').map((r) => r.side).sort();
    expect(sides).toEqual(['house', 'none']);
    // The ceiling follows the house wall, not the 36" railings.
    const room = store.rooms('L1').find((r) => r.tag?.id === tagId)!;
    expect(roomCeilingHeight({ store } as unknown as App, room)).toBe(96);
  });

  it('roofs a porch but not a deck, with no sliver of roof over the railings', () => {
    const roofed = (kind: 'deck' | 'porch'): { covered: boolean; planes: number } => {
      const store = load(house());
      store.commit((d) => void addDeckRoom(d, 'L1', kind, rect(24, 195, 216, 291), { steps: false }));
      const planes = generateRoofPlanes(store.data, store);
      const inside = { x: 120, y: 260 };
      const nearRail = { x: 22, y: 250 };
      return { covered: planes.some((pl) => pointInPolygon(inside, pl.outline) || pointInPolygon(nearRail, pl.outline)), planes: planes.length };
    };
    expect(roofed('porch').covered).toBe(true);
    const deck = roofed('deck');
    expect(deck.covered).toBe(false);
    expect(deck.planes).toBe(4);
  });

  it('counts the deck room and its railings in the materials list', () => {
    const store = load(house());
    store.commit((d) => void addDeckRoom(d, 'L1', 'deck', rect(24, 195, 216, 339), { steps: false }));
    const lines = deckEstimate(store.data, platformsOn(store, 'L1'));
    const qty = (prefix: string): number => lines.filter((l) => l.code.startsWith(prefix)).reduce((s, l) => s + l.qty, 0);
    expect(qty('decking-')).toBeGreaterThan(300);
    expect(qty('ledger-pt-')).toBeGreaterThanOrEqual(16);
    expect(qty('railing-')).toBeGreaterThan(30);
  });

  it('makes no Deck of a sliver between a railing and the walls, and adds no tag on later edits', () => {
    const store = load(house());
    // A 2" wall stub off the corner and a railing back to the wall: a 4" x 4" triangle.
    store.commit((d) => {
      addWallPieces(d, 'L1', { x: 240, y: 0 }, { x: 244, y: 0 }, 2, 96);
      addWallPieces(d, 'L1', { x: 244, y: 0 }, { x: 240, y: 4 }, 3.5, 36, { kind: DECK_RAILING });
    });
    expect(store.rooms('L1').some((r) => Math.abs(polygonArea(r.center)) < 20)).toBe(true);
    const n = store.data.roomTags.length;
    for (let i = 1; i <= 3; i++) store.commit((d) => (d.settings.northAngle = i));
    expect(store.data.roomTags).toHaveLength(n);
    expect(store.data.roomTags.some((t) => t.type === 'deck')).toBe(false);
    expect(load(store.data).data.roomTags).toHaveLength(n);
  });

  it('drops stacked copies of a Deck tag (and their floor materials) from older plans', () => {
    const d = house();
    const at = { x: 43.42, y: 217.94 };
    d.roomTags.push({ id: 'keep', levelId: 'L1', at: { ...at }, type: 'deck' }, { id: 'named', levelId: 'L1', at: { ...at }, type: 'deck', name: 'Mine' });
    for (let i = 0; i < 5; i++) {
      d.roomTags.push({ id: `dup${i}`, levelId: 'L1', at: { ...at }, type: 'deck' });
      d.materials[`dup${i}:floor`] = 'decking-cedar';
    }
    d.materials['keep:floor'] = 'decking-cedar';
    const store = load(d);
    expect(store.data.roomTags.map((t) => t.id).filter((id) => id === 'keep' || id === 'named' || id.startsWith('dup'))).toEqual(['keep', 'named']);
    expect(Object.keys(store.data.materials).filter((k) => k.startsWith('dup'))).toEqual([]);
    expect(store.data.materials['keep:floor']).toBe('decking-cedar');
  });

  it('survives save/load and undo', () => {
    const store = load(house());
    store.commit((d) => void addDeckRoom(d, 'L1', 'deck', rect(24, 195, 216, 339)));
    const again = load(JSON.parse(JSON.stringify(store.data)));
    expect(platformsOn(again, 'L1')).toHaveLength(1);
    expect(deckRailings(again.data).length).toBe(deckRailings(store.data).length);
    store.undo();
    expect(deckRailings(store.data)).toHaveLength(0);
    expect(store.data.roomTags.some((t) => t.type === 'deck')).toBe(false);
  });
});
