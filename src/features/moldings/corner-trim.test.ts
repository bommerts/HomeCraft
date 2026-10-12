import { describe, expect, it } from 'vitest';
import { polygonArea, type Vec2 } from '../../core/geometry';
import { cornerSection, quoinCourses, wallCorners } from './corner-geom';
import { replaceInList, replacedItem } from './replace';
import { profileById } from './profiles';
import type { MoldingItem } from './settings';

const P = (x: number, y: number): Vec2 => ({ x, y });
const round = (v: Vec2): [number, number] => [Math.round(v.x * 1000) / 1000 + 0, Math.round(v.y * 1000) / 1000 + 0];

// An L-shaped house of 6" walls (centrelines): (0,0) (200,0) (200,100) (100,100) (100,200) (0,200).
const L = [P(0, 0), P(200, 0), P(200, 100), P(100, 100), P(100, 200), P(0, 200)];
const walls = L.map((a, i) => ({ id: `w${i}`, a, b: L[(i + 1) % L.length], thickness: 6 }));
const at = (cs: ReturnType<typeof wallCorners>, x: number, y: number) => cs.find((c) => Math.abs(c.p.x - x) < 1e-6 && Math.abs(c.p.y - y) < 1e-6);

describe('corner trim geometry', () => {
  it('finds the outside and inside corners at each joint', () => {
    const cs = wallCorners(walls);
    // Two corners per L joint: one where the outside faces meet, one where the inside faces meet.
    expect(cs).toHaveLength(12);
    const out = at(cs, -3, -3)!;
    expect(out.outside).toBe(true);
    expect(round(out.o1)).toEqual([-1, 0]);
    expect(round(out.o2)).toEqual([0, -1]);
    expect(at(cs, 3, 3)!.outside).toBe(false);
    // The re-entrant joint: the outside faces make an inside corner, the inside faces an outside one.
    expect(at(cs, 103, 103)!.outside).toBe(false);
    expect(at(cs, 97, 97)!.outside).toBe(true);
  });

  it('skips straight joints, free ends and gaps of 180 degrees at a T', () => {
    const straight = [
      { id: 'a', a: P(0, 0), b: P(50, 0), thickness: 6 },
      { id: 'b', a: P(50, 0), b: P(100, 0), thickness: 6 },
    ];
    expect(wallCorners(straight)).toEqual([]);
    const tee = [...straight, { id: 'c', a: P(50, 0), b: P(50, 80), thickness: 4 }];
    const cs = wallCorners(tee);
    expect(cs).toHaveLength(2);
    expect(cs.every((c) => !c.outside && Math.abs(c.p.y - 3) < 1e-6)).toBe(true);
    expect(cs.map((c) => round(c.p)).sort()).toEqual([
      [48, 3],
      [52, 3],
    ]);
  });

  it('wraps a mitred L around an outside corner and into an inside corner', () => {
    const cs = wallCorners(walls);
    const c = at(cs, -3, -3)!;
    const s = cornerSection(c, 4, 4, 1)!;
    expect(Math.abs(polygonArea(s))).toBeCloseTo(4 * 1 * 2 + 1, 6);
    expect(s.map(round)).toContainEqual([-4, -4]);
    const inner = at(cs, 103, 103)!;
    const t = cornerSection(inner, 4, 4, 1)!;
    expect(Math.abs(polygonArea(t))).toBeCloseTo(4 * 1 * 2 - 1, 6);
    expect(cornerSection(c, 0, 4, 1)).toBeNull();
  });

  it('stacks quoin courses in each style', () => {
    const u = quoinCourses(40, 8, 2, 12, 'uniform');
    expect(u.map((k) => k.y0)).toEqual([0, 10, 20, 30]);
    expect(u.every((k) => k.a === 12 && k.b === 12)).toBe(true);
    const s = quoinCourses(40, 8, 2, 12, 'staggered');
    expect(s.slice(0, 2).map((k) => [k.a, k.b])).toEqual([
      [12, 6],
      [6, 12],
    ]);
    const swapped = quoinCourses(40, 8, 2, 12, 'staggered', true);
    expect([swapped[0].a, swapped[0].b]).toEqual([6, 12]);
    const m = quoinCourses(40, 8, 2, 12, 'mirrored');
    expect(m.slice(0, 2).map((k) => [k.a, k.b])).toEqual([
      [12, 12],
      [6, 6],
    ]);
    // Whole blocks only.
    expect(quoinCourses(17, 8, 2, 12, 'uniform')).toHaveLength(1);
    expect(quoinCourses(0, 8, 2, 12, 'uniform')).toEqual([]);
  });
});

describe('Replace Moldings', () => {
  const list = (): MoldingItem[] => [
    { profile: 'base-colonial', type: 'base', height: 5.25, vOffset: 0, width: 0.9 },
    { profile: 'chair-rail', type: 'chair', height: 2.5, vOffset: 34 },
    { profile: 'crown-classic', type: 'crown', height: 5.25, vOffset: 0 },
  ];

  it('replaces the clicked profile, keeping its type and offsets', () => {
    const p = profileById('crown-cove')!;
    const l = list();
    const r = replacedItem(l[1], p);
    expect(r).toMatchObject({ profile: p.id, type: 'chair', vOffset: 34, height: p.size });
    const base = profileById('base-craftsman')!;
    const l2 = list();
    expect(replaceInList(l2, 0, base)).toBe(1);
    expect(l2[0]).toMatchObject({ profile: 'base-craftsman', type: 'base', vOffset: 0, height: base.size });
    expect(l2[0].width).toBeUndefined();
    expect(l2[1].profile).toBe('chair-rail');
    // Already that profile: nothing to do.
    expect(replaceInList(l2, 0, base)).toBe(0);
  });

  it('in the plan, replaces every molding of the profile’s type', () => {
    const base = profileById('base-colonial')!;
    const l = list();
    l[0] = { ...l[0], profile: 'base-colonial', height: 3 };
    l.push({ profile: 'base-colonial', type: 'base', height: 1, vOffset: 0 });
    expect(replaceInList(l, null, base)).toBe(2);
    expect(l.filter((m) => m.type === 'base').every((m) => m.height === base.size)).toBe(true);
    expect(l[2].profile).toBe('crown-classic');
  });
});
