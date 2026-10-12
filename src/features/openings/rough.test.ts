// Rough Opening and Framing panel values [M p.598-601] and the wall framing
// that follows them.

import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type Opening } from '../../core/model';
import '../walls/index';
import type { Member } from '../framing/members';
import { FRAMING_DEFAULTS } from '../framing/settings';
import { frameWalls } from '../framing/walls';
import { roughOpening, sanitizeRough } from './rough';

const win = (extra: Partial<Opening> = {}): Opening => ({ id: 'o1', wallId: 'w', kind: 'window', offset: 72, width: 36, height: 48, sill: 32, ...extra });

function framed(extra: Partial<Opening>): Member[] {
  const d = emptyPlan();
  const w = addWall(d, 'L1', { x: 0, y: 0 }, { x: 144, y: 0 }, 4.5, 96);
  d.openings.push(win({ wallId: w.id, ...extra }));
  const store = new PlanStore();
  store.load(d);
  return frameWalls(store, 'L1', { settings: FRAMING_DEFAULTS });
}

describe('rough openings', () => {
  it('defaults to 1" gaps for doors and 1/2" for windows, one trimmer (two past 6\') and one king', () => {
    expect(roughOpening(win())).toMatchObject({ side: 0.5, top: 0.5, bottom: 0.5, width: 37, height: 49, trimmers: 1, kings: 1, headerSize: null });
    const door: Opening = { ...win(), kind: 'door', sill: 0, width: 36, height: 80 };
    expect(roughOpening(door)).toMatchObject({ side: 1, top: 1, bottom: 0, width: 38, height: 81 });
    expect(roughOpening({ ...door, width: 96 }).trimmers).toBe(2);
  });

  it('uses the opening\'s own clearances, header size, trimmers and kings', () => {
    const o = win({ roSide: 0.75, roTop: 2, roBottom: 1, headerSize: '2x10', trimmers: 2, kings: 2 });
    expect(roughOpening(o)).toMatchObject({ side: 0.75, top: 2, bottom: 1, width: 37.5, height: 51, headerSize: '2x10', trimmers: 2, kings: 2 });
    const bad = win({ roSide: Number.NaN, headerSize: '9x9', kings: Number.POSITIVE_INFINITY });
    sanitizeRough(bad);
    expect([bad.roSide, bad.headerSize, bad.kings]).toEqual([undefined, undefined, undefined]);
  });

  it('frames the wall from them: trimmers and kings each side, the header size, the rough sill', () => {
    const count = (ms: Member[], role: Member['role']): number => ms.filter((m) => m.role === role).length;
    const plain = framed({});
    expect([count(plain, 'jack'), count(plain, 'king')]).toEqual([2, 2]);
    expect(plain.find((m) => m.role === 'header')!.size).toBe('2x6');
    const custom = framed({ trimmers: 2, kings: 2, headerSize: '2x10', roBottom: 2 });
    expect([count(custom, 'jack'), count(custom, 'king')]).toEqual([4, 4]);
    expect(custom.find((m) => m.role === 'header')!.size).toBe('2x10');
    const sill = (ms: Member[]): Member => ms.find((m) => m.role === 'rough-sill')!;
    expect(Math.max(sill(plain).a.y, sill(plain).b.y) - Math.max(sill(custom).a.y, sill(custom).b.y)).toBeCloseTo(1.5, 5);
  });
});
