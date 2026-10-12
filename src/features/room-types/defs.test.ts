import { describe, expect, it } from 'vitest';
import { emptyPlan, type PlanData } from '../../core/model';
import { CORE_TYPE_IDS, ROOM_TYPE_DEFS, trimClassOf, typeDef } from './defs';
import { applyTypeDefaults, syncTypeDefaults } from './types';

function withTag(type?: string): PlanData {
  const d = emptyPlan();
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: { x: 0, y: 0 }, type });
  return d;
}

describe('room type table', () => {
  it('keeps every core id and has unique ids', () => {
    const ids = ROOM_TYPE_DEFS.map((t) => t.id);
    for (const id of [...CORE_TYPE_IDS, 'deck', 'open-below']) expect(ids).toContain(id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('gives hybrid and exterior functions their kinds', () => {
    expect(typeDef('garage')?.kind).toBe('garage');
    expect(typeDef('porch')?.kind).toBe('porch');
    expect(typeDef('deck')?.kind).toBe('exterior');
    expect(typeDef('patio')?.kind).toBe('exterior');
    expect(typeDef('attic')?.kind).toBe('attic');
    expect(typeDef('open-below')?.kind).toBe('open-below');
    expect(typeDef('kitchen')?.kind).toBeUndefined();
    // Chief's Court (exterior) and Slab (hybrid) functions, and Ensuite.
    expect(typeDef('court')?.kind).toBe('exterior');
    expect(typeDef('court')?.fn).toBe('court');
    expect(typeDef('slab')?.kind).toBe('slab');
    expect(typeDef('ensuite')?.label).toBe('Ensuite');
  });

  it('classes trim by type, and unknown types by kind', () => {
    expect(trimClassOf('dining', 'interior')).toBe('formal');
    expect(trimClassOf('closet', 'interior')).toBe('utility');
    expect(trimClassOf('garage', 'garage')).toBe('none');
    expect(trimClassOf('someone-elses-type', 'interior')).toBe('standard');
    expect(trimClassOf('kitchen', 'exterior')).toBe('none');
  });
});

describe('applying type defaults', () => {
  it('sets the floor finish and records it', () => {
    const d = withTag('bedroom');
    applyTypeDefaults(d, 'r1', 'bedroom');
    expect(d.materials['r1:floor']).toBe('carpet-beige');
    expect(d.roomTags[0].typeApplied).toEqual({ type: 'bedroom', floor: 'carpet-beige' });
  });

  it("replaces the previous type's finishes but keeps one the user painted", () => {
    const d = withTag('garage');
    applyTypeDefaults(d, 'r1', 'garage');
    expect(d.materials['r1:floor']).toBe('concrete');
    expect(d.materials['r1:ceiling']).toBe('paint-white');
    d.roomTags[0].type = 'kitchen';
    applyTypeDefaults(d, 'r1', 'kitchen');
    expect(d.materials['r1:floor']).toBe('tile-beige-18');
    expect(d.materials['r1:ceiling']).toBeUndefined();
    // The user paints the floor; a new type leaves it.
    d.materials['r1:floor'] = 'floor-walnut';
    applyTypeDefaults(d, 'r1', 'bath');
    expect(d.materials['r1:floor']).toBe('floor-walnut');
    // Back to Unspecified: nothing type-applied remains.
    d.materials['r1:floor'] = 'tile-white-12';
    d.roomTags[0].typeApplied = { type: 'bath', floor: 'tile-white-12' };
    applyTypeDefaults(d, 'r1', 'unspecified');
    expect(d.materials['r1:floor']).toBeUndefined();
  });

  it('syncs rooms typed elsewhere (older files, other features) once', () => {
    const d = withTag('bath');
    d.roomTags.push({ id: 'r2', levelId: 'L1', at: { x: 0, y: 0 } });
    d.roomTags.push({ id: 'r3', levelId: 'L1', at: { x: 0, y: 0 }, type: 'kitchen' });
    d.materials['r3:floor'] = 'floor-oak';
    syncTypeDefaults(d);
    expect(d.materials['r1:floor']).toBe('tile-white-12');
    expect(d.roomTags[1].typeApplied).toBeUndefined();
    // A floor painted before the type was recorded is the user's.
    expect(d.materials['r3:floor']).toBe('floor-oak');
    const before = JSON.stringify(d);
    syncTypeDefaults(d);
    expect(JSON.stringify(d)).toBe(before);
  });
});
