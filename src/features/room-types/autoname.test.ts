import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, newId, PlanStore, type PlanData } from '../../core/model';
import { registerCatalogItem } from '../../core/registry';
import { autoNameSuggestions, inferRoomType, type RoomEvidence, type RoomItem } from './autoname';

const SQFT = 144;
const ev = (items: RoomItem[], over: Partial<RoomEvidence> = {}): RoomEvidence => ({
  area: 160 * SQFT,
  width: 160,
  depth: 144,
  doors: 1,
  exteriorDoors: 0,
  items,
  ...over,
});
const item = (name: string, category = 'Furniture', keywords?: string[]): RoomItem => ({ name, category, keywords });

describe('inferring room types from contents', () => {
  it('beds make bedrooms; a king bed the primary bedroom', () => {
    expect(inferRoomType(ev([item('Queen Bed', 'Furniture/Bedroom'), item('Nightstand', 'Furniture/Bedroom')]))?.type).toBe('bedroom');
    expect(inferRoomType(ev([item('King Bed', 'Furniture/Bedroom')]))?.type).toBe('primary-bedroom');
    // A bedside table alone is not a bed.
    expect(inferRoomType(ev([item('Bedside Table', 'Furniture/Bedroom')]))).toBeNull();
  });

  it('toilets, tubs and showers make bathrooms', () => {
    const small = { area: 45 * SQFT, width: 96, depth: 68 };
    expect(inferRoomType(ev([item('Toilet', 'Plumbing/Toilets'), item('Shower Stall', 'Plumbing/Showers')], small))?.type).toBe('bath');
    expect(inferRoomType(ev([item('Toilet', 'Plumbing/Toilets'), item('Pedestal Sink', 'Plumbing/Sinks')], small))?.type).toBe('half-bath');
    expect(
      inferRoomType(ev([item('Toilet', 'Plumbing'), item('Freestanding Tub', 'Plumbing'), item('Walk-in Shower', 'Plumbing'), item('Double Vanity', 'Cabinets/Bath')]))?.type,
    ).toBe('primary-bath');
  });

  it('ranges, refrigerators and cabinet runs make kitchens', () => {
    expect(inferRoomType(ev([item('Range 30"', 'Appliances/Cooking')]))?.type).toBe('kitchen');
    expect(inferRoomType(ev([item('Refrigerator', 'Appliances')]))?.type).toBe('kitchen');
    const cabs = [item('Base Cabinet 24"', 'Cabinets/Base'), item('Base Cabinet 36"', 'Cabinets/Base'), item('Sink Base 36"', 'Cabinets/Base')];
    expect(inferRoomType(ev(cabs))?.type).toBe('kitchen');
  });

  it('a car makes a garage, a washer a laundry', () => {
    expect(inferRoomType(ev([item('Sedan', 'Outdoor/Vehicles', ['car'])]))?.type).toBe('garage');
    expect(inferRoomType(ev([item('Front-Load Washer', 'Appliances/Laundry')]))?.type).toBe('laundry');
  });

  it('closet rods and small rooms make closets', () => {
    expect(inferRoomType(ev([item('Closet Rod and Shelf', 'Furniture/Storage')], { area: 24 * SQFT, width: 72, depth: 48 }))?.type).toBe('closet');
    expect(inferRoomType(ev([item('Closet Rod', 'Furniture/Storage')], { area: 60 * SQFT, width: 120, depth: 72 }))?.type).toBe('walk-in-closet');
    expect(inferRoomType(ev([], { area: 20 * SQFT, width: 60, depth: 48, doors: 1 }))?.type).toBe('closet');
  });

  it('a long narrow room with several doors is a hall', () => {
    expect(inferRoomType(ev([], { area: 4 * 20 * SQFT, width: 240, depth: 48, doors: 4 }))).toEqual({ type: 'hall', reason: 'long and narrow, 4 doors' });
    // Narrow but with one door: not a hall.
    expect(inferRoomType(ev([], { area: 4 * 20 * SQFT, width: 240, depth: 48, doors: 1 }))?.type).not.toBe('hall');
  });

  it('leaves an empty ordinary room alone', () => {
    expect(inferRoomType(ev([]))).toBeNull();
  });
});

describe('auto-naming a plan', () => {
  registerCatalogItem({
    id: 'test-queen-bed',
    name: 'Queen Bed',
    category: 'Furniture/Bedroom',
    width: 60,
    depth: 80,
    height: 24,
    symbol: () => {},
    model: (_o, kit) => kit.group(),
  });

  function plan(): PlanData {
    const d = emptyPlan();
    const P = (x: number, y: number) => ({ x: x * 12, y: y * 12 });
    const ext = [P(0, 0), P(30, 0), P(30, 14), P(0, 14)];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', ext[i], ext[(i + 1) % 4], 6, 96);
    addWall(d, 'L1', P(14, 0), P(14, 14), 4, 96);
    addWall(d, 'L1', P(26, 0), P(26, 14), 4, 96);
    addWall(d, 'L1', P(26, 7), P(30, 7), 4, 96);
    // A bed in the left room and in the right room, a typed middle room.
    const bed = (x: number, y: number) => d.objects.push({ id: newId('obj'), levelId: 'L1', catalogId: 'test-queen-bed', x: x * 12, y: y * 12, rotation: 0, width: 60, depth: 80, height: 24, elevation: 0 });
    bed(7, 7);
    bed(20, 7);
    d.roomTags.push({ id: 'typed', levelId: 'L1', at: P(20, 7), type: 'office' });
    return d;
  }

  it('names only Unspecified rooms, and a small empty room as a closet', () => {
    const store = new PlanStore();
    store.load(plan());
    const found = autoNameSuggestions(store);
    const byX = found.map((s) => ({ x: Math.round(s.room.inner[0].x / 12), type: s.type })).sort((a, b) => a.x - b.x);
    // Left room: the bed; the middle room is typed (office) and skipped; the two 4' x 7' rooms are closets.
    expect(found.some((s) => s.room.tag?.id === 'typed')).toBe(false);
    expect(byX[0].type).toBe('bedroom');
    expect(byX.map((r) => r.type)).toEqual(['bedroom', 'closet', 'closet']);
  });
});
