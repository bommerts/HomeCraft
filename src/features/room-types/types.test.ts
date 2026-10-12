import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { roomKind, roomTypes } from '../../core/registry';
import { countsAsConditioned, countsAsLiving } from './area';
import { applyTypeDefaults, copyType, dropDeletedTypes, editType, planType, planTypes, registerBuiltinTypes, syncRoomTypeRegistry, syncTypeDefaults } from './types';

registerBuiltinTypes();

function withTag(type?: string): PlanData {
  const d = emptyPlan();
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: { x: 0, y: 0 }, type });
  return d;
}

describe('plan room types', () => {
  it('lists the built-in types with Chief functions and area defaults', () => {
    const list = planTypes(null);
    const kitchen = list.find((t) => t.id === 'kitchen')!;
    expect(kitchen.fn).toBe('interior');
    expect(kitchen.living).toBe(true);
    expect(kitchen.conditioned).toBe(true);
    const court = list.find((t) => t.id === 'court')!;
    expect(court.kind).toBe('exterior');
    expect(court.living).toBe(false);
    const below = list.find((t) => t.id === 'open-below')!;
    expect(below.conditioned).toBe(true);
    expect(below.living).toBe(false);
    expect(list.find((t) => t.id === 'slab')!.kind).toBe('slab');
  });

  it('renames a type and changes its function; the registry follows', () => {
    const d = withTag('bonus');
    editType(d, 'bonus', (e) => {
      e.label = 'Flex Room';
      e.fn = 'garage';
    });
    syncRoomTypeRegistry(d);
    expect(planType(d, 'bonus')!.label).toBe('Flex Room');
    expect(roomTypes.get('bonus')!.label).toBe('Flex Room');
    expect(roomTypes.get('bonus')!.kind).toBe('garage');
    // Another plan without the edit puts the built-in back.
    syncRoomTypeRegistry(emptyPlan());
    expect(roomTypes.get('bonus')!.label).toBe('Bonus Room');
    expect(roomTypes.get('bonus')!.kind ?? 'interior').toBe('interior');
  });

  it('copies a type into a plan type that inherits its defaults', () => {
    const d = withTag();
    const id = copyType(d, 'primary-bath', 'Ensuite 2', () => 'rt-test');
    expect(id).toBe('rt-test');
    const t = planType(d, id)!;
    expect(t.custom).toBe(true);
    expect(t.label).toBe('Ensuite 2');
    expect(t.floor).toBe('tile-marble');
    expect(t.trim).toBe('standard');
    syncRoomTypeRegistry(d);
    expect(roomTypes.get(id)!.label).toBe('Ensuite 2');
    d.roomTags[0].type = id;
    applyTypeDefaults(d, 'r1', id);
    expect(d.materials['r1:floor']).toBe('tile-marble');
  });

  it("follows a type's new finish in rooms that still have its default", () => {
    const d = withTag('bedroom');
    d.roomTags.push({ id: 'r2', levelId: 'L1', at: { x: 0, y: 0 }, type: 'bedroom' });
    applyTypeDefaults(d, 'r1', 'bedroom');
    applyTypeDefaults(d, 'r2', 'bedroom');
    d.materials['r2:floor'] = 'floor-walnut';
    editType(d, 'bedroom', (e) => (e.floor = 'floor-oak'));
    syncTypeDefaults(d);
    expect(d.materials['r1:floor']).toBe('floor-oak');
    expect(d.roomTags[0].typeApplied?.floor).toBe('floor-oak');
    // The painted room keeps its finish.
    expect(d.materials['r2:floor']).toBe('floor-walnut');
  });

  it('deleting a type makes its rooms Unspecified and hides it from the list', () => {
    const d = withTag('den');
    editType(d, 'den', (e) => (e.deleted = true));
    dropDeletedTypes(d);
    expect(d.roomTags[0].type).toBeUndefined();
    expect(planTypes(d).some((t) => t.id === 'den')).toBe(false);
    expect(planTypes(d, { deleted: true }).some((t) => t.id === 'den')).toBe(true);
  });

  it('living and conditioned area follow the type, and a room can override', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 168 },
      { x: 0, y: 168 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    d.roomTags.push({ id: 'g', levelId: 'L1', at: { x: 120, y: 84 }, type: 'kitchen' });
    const store = new PlanStore();
    store.load(d);
    let room = store.rooms('L1')[0];
    expect(countsAsLiving(store, room)).toBe(true);
    store.commit((x) => editType(x, 'kitchen', (e) => (e.living = false)));
    room = store.rooms('L1')[0];
    expect(countsAsLiving(store, room)).toBe(false);
    expect(countsAsConditioned(store, room)).toBe(true);
    store.commit((x) => (x.roomTags[0].livingArea = true));
    room = store.rooms('L1')[0];
    expect(countsAsLiving(store, room)).toBe(true);
    syncRoomTypeRegistry(store.data);
    expect(roomKind(room)).toBe('interior');
    syncRoomTypeRegistry(emptyPlan());
  });
});
