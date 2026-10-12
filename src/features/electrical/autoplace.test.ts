import { describe, expect, it } from 'vitest';
import { dist, dot, sub, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import '../rooms/index';
import {
  clearOfLabel,
  CORNER_CLEARANCE,
  DOOR_CLEARANCE,
  MAX_REACH,
  planCeilingLights,
  planExteriorOutlets,
  planRoomOutlets,
  planSinkLights,
  planSwitches,
  roomEdges,
  roomUse,
  wallSpaces,
  worstGap,
  type AutoFixture,
  type AutoSettings,
} from './autoplace';
import { autoOpenings, autoRoom, autoWalls, exteriorWallsOf } from './collect';
import { ID } from './ids';

const SETTINGS: AutoSettings = { outletHeight: 14, aboveCabinet: 6, garageHeight: 48, switchHeight: 48 };
const P = (x: number, y: number): Vec2 => ({ x, y });

/** A 16' x 12' room (6" walls) with a 36" door in the bottom wall, centred 60" from its end. */
function roomPlan(type: string, door = true): PlanData {
  const d = emptyPlan();
  addWall(d, 'L1', P(0, 0), P(192, 0), 6, 96);
  addWall(d, 'L1', P(192, 0), P(192, 144), 6, 96);
  addWall(d, 'L1', P(192, 144), P(0, 144), 6, 96);
  addWall(d, 'L1', P(0, 144), P(0, 0), 6, 96);
  const bottom = d.walls.find((w) => w.a.y === 144 && w.b.y === 144)!;
  if (door) d.openings.push({ id: 'door1', wallId: bottom.id, kind: 'door', offset: 60, width: 36, height: 80, sill: 0 });
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(96, 72), type });
  return d;
}

function setup(type: string, fixtures: AutoFixture[] = [], door = true) {
  const store = new PlanStore();
  store.load(roomPlan(type, door));
  const walls = autoWalls(store, 'L1');
  const openings = autoOpenings(store, 'L1');
  const room = autoRoom(store, store.rooms('L1')[0]);
  const edges = roomEdges(room, walls, openings, fixtures);
  return { store, walls, openings, room, edges };
}

describe('auto place outlets', () => {
  it('spaces outlets so no point of wall space is more than 6 feet from one, skipping the door', () => {
    const { room, edges, store } = setup('bedroom');
    expect(room.use).toBe('bedroom');
    const spots = planRoomOutlets(room, edges, SETTINGS);
    const spaces = wallSpaces(edges);
    // The door breaks the perimeter into one open run of wall space.
    expect(spaces).toHaveLength(1);
    expect(spaces[0].closed).toBe(false);
    expect(spaces[0].length).toBeCloseTo(2 * (186 + 138) - 36, 0);
    expect(spots).toHaveLength(Math.ceil(spaces[0].length / 144));
    expect(worstGap(spaces[0], edges, spots.map((s) => s.at))).toBeLessThanOrEqual(MAX_REACH + 1e-6);
    // Every outlet is a 110V duplex at 14" on a wall face, clear of the door and the corners.
    const door = store.data.openings[0];
    const wall = store.wall(door.wallId)!;
    const doorCenter = P(wall.a.x + (wall.b.x - wall.a.x) * (door.offset / 192), 144);
    for (const s of spots) {
      expect(s.catalogId).toBe(ID.outletDuplex);
      expect(s.center).toBe(14);
      if (Math.abs(s.at.y - 141) < 0.01) expect(Math.abs(s.at.x - doorCenter.x)).toBeGreaterThanOrEqual(door.width / 2 + DOOR_CLEARANCE - 1e-6);
      const corners = room.inner;
      for (const c of corners) expect(dist(c, s.at)).toBeGreaterThanOrEqual(CORNER_CLEARANCE - 1e-6);
      // The front faces into the room.
      expect(dot(s.inward, sub(P(96, 72), s.at))).toBeGreaterThan(0);
    }
  });

  it('treats a room without doors as one continuous loop', () => {
    const { edges, room } = setup('living', [], false);
    const spaces = wallSpaces(edges);
    expect(spaces).toHaveLength(1);
    expect(spaces[0].closed).toBe(true);
    const spots = planRoomOutlets(room, edges, SETTINGS);
    expect(worstGap(spaces[0], edges, spots.map((s) => s.at))).toBeLessThanOrEqual(MAX_REACH + 1e-6);
  });

  it('puts GFCI outlets every 4 feet over kitchen counters and a dedicated one behind the refrigerator', () => {
    // 10' of base cabinets along the top wall (inside face y = 3), 24" deep, and a fridge beside them.
    const fixtures: AutoFixture[] = [
      { kind: 'base', x: 3 + 60, y: 3 + 12, rotation: 0, width: 120, depth: 24 },
      { kind: 'fridge', x: 3 + 120 + 18, y: 3 + 15, rotation: 0, width: 36, depth: 30 },
    ];
    const { room, edges } = setup('kitchen', fixtures);
    expect(room.use).toBe('kitchen');
    const spots = planRoomOutlets(room, edges, SETTINGS);
    const counter = spots.filter((s) => s.reason === 'counter');
    expect(counter).toHaveLength(Math.ceil(120 / 48));
    for (const s of counter) {
      expect(s.catalogId).toBe(ID.outletGfci);
      expect(s.center).toBe(42);
      expect(s.at.y).toBeCloseTo(3, 6);
    }
    // No point of the counter is more than 24" from a counter outlet.
    const xs = counter.map((s) => s.at.x).sort((a, b) => a - b);
    for (let x = 3; x <= 123; x++) expect(Math.min(...xs.map((q) => Math.abs(q - x)))).toBeLessThanOrEqual(24 + 1e-6);
    const fridge = spots.filter((s) => s.reason === 'appliance');
    expect(fridge).toHaveLength(1);
    expect(fridge[0].at.x).toBeCloseTo(141, 6);
    // General wall outlets stay off the cabinet and fridge wall run.
    for (const s of spots.filter((x) => x.reason === 'wall')) expect(s.at.y > 3.5 || s.at.x > 159).toBe(true);
  });

  it('keeps outlets off the wall hidden by the side of a fridge standing beside it', () => {
    // A 36" French-door fridge backed onto the left wall, 1 3/4" off the top wall (the audit's kitchen).
    const fixtures: AutoFixture[] = [{ kind: 'fridge', x: 3 + 16.5, y: 3 + 1.75 + 18, rotation: -Math.PI / 2, width: 36, depth: 33 }];
    const { room, edges } = setup('kitchen', fixtures);
    const top = edges.find((e) => Math.abs(e.a.y - 3) < 0.01 && Math.abs(e.b.y - 3) < 0.01)!;
    expect(top.blocks.some((b) => b.s0 <= 0.5 && b.s1 >= 32)).toBe(true);
    const spots = planRoomOutlets(room, edges, SETTINGS);
    for (const s of spots.filter((x) => x.reason === 'wall' && Math.abs(x.at.y - 3) < 0.01)) expect(s.at.x).toBeGreaterThan(3 + 33);
    // Its own outlet still goes behind it, on the left wall.
    const behind = spots.filter((x) => x.reason === 'appliance');
    expect(behind).toHaveLength(1);
    expect(behind[0].at.x).toBeCloseTo(3, 6);
  });

  it('puts a light above each sink (Chief: Auto Place Outlets)', () => {
    const fixtures: AutoFixture[] = [
      { kind: 'base', x: 3 + 30, y: 3 + 12, rotation: 0, width: 60, depth: 24 },
      { kind: 'sink', x: 3 + 78, y: 3 + 12, rotation: 0, width: 36, depth: 24 },
    ];
    const { room, edges } = setup('kitchen', fixtures);
    const lights = planSinkLights(room, edges, ID.recessed4);
    expect(lights).toHaveLength(1);
    expect(lights[0].catalogId).toBe(ID.recessed4);
    expect(lights[0].at.x).toBeCloseTo(81, 1);
    expect(lights[0].at.y).toBeCloseTo(15, 1);
    // Counter outlets stay clear of the sink.
    for (const s of planRoomOutlets(room, edges, SETTINGS).filter((x) => x.reason === 'counter')) expect(Math.abs(s.at.x - 81)).toBeGreaterThanOrEqual(12);
  });

  it('moves a small single fixture just off the room label, keeping clear of the walls', () => {
    const poly = [P(0, 0), P(116, 0), P(116, 162), P(0, 162)];
    const label = { minX: 28, maxX: 88, minY: 70, maxY: 92 };
    const at = clearOfLabel(P(58, 81), 10.5, label, poly);
    // Tall room: along y, below the label.
    expect(at.x).toBe(58);
    expect(at.y).toBeGreaterThanOrEqual(92 + 10.5);
    expect(162 - at.y).toBeGreaterThanOrEqual(10.5 + 12);
    // Nothing to do when it doesn't collide.
    expect(clearOfLabel(P(58, 20), 10.5, label, poly)).toEqual(P(58, 20));
  });

  it('classifies rooms like Chief Architect', () => {
    expect(roomUse('exterior', 'deck', 'Deck')).toBe('skip');
    expect(roomUse('garage', 'garage', 'Garage')).toBe('garage');
    expect(roomUse('interior', 'bath', 'Primary Bath')).toBe('bath');
    expect(roomUse('interior', undefined, 'Walk-in Closet')).toBe('closet');
  });

  it('uses GFCI outlets in garages', () => {
    const { room, edges } = setup('garage');
    const spots = planRoomOutlets(room, edges, SETTINGS);
    expect(spots.length).toBeGreaterThan(0);
    expect(spots.every((s) => s.catalogId === ID.outletGfci && s.center === 48)).toBe(true);
  });

  it('places one weatherproof outlet on the front and back walls', () => {
    const { store, walls, openings } = setup('living');
    const ext = exteriorWallsOf(store, 'L1', walls, openings);
    const spots = planExteriorOutlets(ext, SETTINGS);
    expect(spots).toHaveLength(2);
    expect(spots.every((s) => s.catalogId === ID.outletWp)).toBe(true);
    const front = spots.find((s) => s.inward.y > 0.5)!;
    const back = spots.find((s) => s.inward.y < -0.5)!;
    expect(front.at.y).toBeCloseTo(147, 6);
    expect(back.at.y).toBeCloseTo(-3, 6);
    // Beside the front door, clear of it.
    expect(Math.abs(front.at.x - 132)).toBeGreaterThanOrEqual(18 + DOOR_CLEARANCE);
  });
});

describe('auto place lights', () => {
  it('lays a recessed grid in kitchens and one fixture elsewhere', () => {
    const k = setup('kitchen');
    const grid = planCeilingLights(k.room);
    expect(grid.length).toBeGreaterThan(1);
    expect(grid.every((g) => g.catalogId === ID.recessed6)).toBe(true);
    const b = setup('bedroom');
    expect(planCeilingLights(b.room)).toHaveLength(1);
  });

  it('puts a switch on the latch side of the door', () => {
    const { room, edges, walls } = setup('bedroom');
    const sw = planSwitches(room, edges, walls, SETTINGS);
    expect(sw).toHaveLength(1);
    // Hinge at the wall's end a (the right-hand end of the bottom wall, x = 192): latch toward x = 0.
    const door = 192 - 60;
    expect(sw[0].at.y).toBeCloseTo(141, 6);
    expect(sw[0].center).toBe(48);
    expect(Math.abs(sw[0].at.x - door)).toBeCloseTo(18 + 6, 6);
  });
});
