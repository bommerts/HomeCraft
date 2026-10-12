import { describe, expect, it } from 'vitest';
import { chainOrder, controlledLoads, switchLabel, switchWays, type CircuitDevice } from './circuits';

const sw = (id: string, x = 0, y = 0): CircuitDevice => ({ id, role: 'switch', at: { x, y } });
const load = (id: string, x = 0, y = 0): CircuitDevice => ({ id, role: 'load', at: { x, y } });

describe('switch type detection', () => {
  it('a switch alone on its loads is single-pole', () => {
    const ways = switchWays([sw('s1'), load('l1'), load('l2')], [
      { from: 's1', to: 'l1' },
      { from: 'l1', to: 'l2' },
    ]);
    expect(ways.get('s1')).toBe(1);
  });

  it('two switches wired to the same light become 3-ways', () => {
    const devices = [sw('s1'), sw('s2', 200, 0), load('l1', 100, 0)];
    const ways = switchWays(devices, [
      { from: 's1', to: 'l1' },
      { from: 's2', to: 'l1' },
    ]);
    expect(ways.get('s1')).toBe(3);
    expect(ways.get('s2')).toBe(3);
  });

  it('detects a shared load through a daisy chain of fixtures', () => {
    const devices = [sw('a'), sw('b', 300, 0), load('l1', 100, 0), load('l2', 200, 0), load('l3', 0, 300)];
    const wires = [
      { from: 'a', to: 'l1' },
      { from: 'l1', to: 'l2' },
      { from: 'b', to: 'l2' },
    ];
    expect(controlledLoads(devices, wires).get('a')).toEqual(new Set(['l1', 'l2']));
    const ways = switchWays(devices, wires);
    expect([ways.get('a'), ways.get('b')]).toEqual([3, 3]);
  });

  it('three switches on one load: the outer two are 3-ways, the middle one a 4-way', () => {
    const devices = [sw('left', 0, 0), sw('mid', 150, 10), sw('right', 300, 0), load('l', 150, 100)];
    const wires = ['left', 'mid', 'right'].map((s) => ({ from: s, to: 'l' }));
    const ways = switchWays(devices, wires);
    expect(ways.get('left')).toBe(3);
    expect(ways.get('right')).toBe(3);
    expect(ways.get('mid')).toBe(4);
  });

  it('a traveler between two switches makes them 3-ways', () => {
    const ways = switchWays([sw('s1'), sw('s2', 100, 0), load('l')], [
      { from: 's1', to: 's2' },
      { from: 's2', to: 'l' },
    ]);
    expect(ways.get('s1')).toBe(3);
    expect(ways.get('s2')).toBe(3);
  });

  it('separate circuits stay single-pole and other objects end a path', () => {
    const devices: CircuitDevice[] = [sw('s1'), sw('s2'), load('l1'), load('l2'), { id: 'cab', role: 'other', at: { x: 0, y: 0 } }];
    const ways = switchWays(devices, [
      { from: 's1', to: 'l1' },
      { from: 's2', to: 'l2' },
      { from: 'l1', to: 'cab' },
      { from: 'cab', to: 'l2' },
    ]);
    expect(ways.get('s1')).toBe(1);
    expect(ways.get('s2')).toBe(1);
  });

  it('labels switches like a plan legend', () => {
    expect(switchLabel(1)).toBe('S');
    expect(switchLabel(3)).toBe('S3');
    expect(switchLabel(4)).toBe('S4');
    expect(switchLabel(1, 'D')).toBe('SD');
    expect(switchLabel(3, 'D')).toBe('S3D');
  });

  it('orders a daisy chain by nearest neighbour', () => {
    const order = chainOrder({ x: 0, y: 0 }, [
      { id: 'c', at: { x: 30, y: 0 } },
      { id: 'a', at: { x: 10, y: 0 } },
      { id: 'b', at: { x: 20, y: 0 } },
    ]);
    expect(order.map((o) => o.id)).toEqual(['a', 'b', 'c']);
  });
});
