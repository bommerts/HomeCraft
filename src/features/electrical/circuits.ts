// Pure circuit analysis on the wiring graph: which loads each switch
// controls, and the automatic switch type (single-pole, 3-way, 4-way) that
// follows from how many switches control the same loads.

import type { Vec2 } from '../../core/geometry';

export interface CircuitDevice {
  id: string;
  /** Switches control loads; loads (lights, fans, outlets) chain to each other; 'other' ends a path. */
  role: 'switch' | 'load' | 'other';
  /** Plan position (used to choose which switches of a 4-way group are the 3-ways). */
  at: Vec2;
}

export interface CircuitWire {
  from: string;
  to: string;
}

function adjacency(wires: CircuitWire[]): Map<string, string[]> {
  const adj = new Map<string, string[]>();
  const link = (a: string, b: string): void => {
    let list = adj.get(a);
    if (!list) adj.set(a, (list = []));
    if (!list.includes(b)) list.push(b);
  };
  for (const w of wires) {
    if (w.from === w.to) continue;
    link(w.from, w.to);
    link(w.to, w.from);
  }
  return adj;
}

/**
 * The loads each switch controls: every load reachable from the switch along
 * wires, passing through other loads (daisy-chained fixtures) but not through
 * other switches or non-electrical objects.
 */
export function controlledLoads(devices: CircuitDevice[], wires: CircuitWire[]): Map<string, Set<string>> {
  const byId = new Map(devices.map((d) => [d.id, d]));
  const adj = adjacency(wires);
  const out = new Map<string, Set<string>>();
  for (const s of devices) {
    if (s.role !== 'switch') continue;
    const loads = new Set<string>();
    const seen = new Set<string>([s.id]);
    const queue = [s.id];
    while (queue.length) {
      const cur = queue.shift()!;
      for (const nb of adj.get(cur) ?? []) {
        if (seen.has(nb)) continue;
        seen.add(nb);
        const dev = byId.get(nb);
        if (dev?.role !== 'load') continue;
        loads.add(nb);
        queue.push(nb);
      }
    }
    out.set(s.id, loads);
  }
  return out;
}

/**
 * Groups of switches that control the same loads: switches sharing at least
 * one controlled load, or wired directly to each other (travelers), belong
 * together. Single switches form groups of one.
 */
export function switchGroups(devices: CircuitDevice[], wires: CircuitWire[]): string[][] {
  const switches = devices.filter((d) => d.role === 'switch').map((d) => d.id);
  const isSwitch = new Set(switches);
  const parent = new Map(switches.map((id) => [id, id]));
  const find = (x: string): string => {
    let r = x;
    while (parent.get(r) !== r) r = parent.get(r)!;
    let c = x;
    while (parent.get(c) !== r) {
      const next = parent.get(c)!;
      parent.set(c, r);
      c = next;
    }
    return r;
  };
  const union = (a: string, b: string): void => {
    const ra = find(a);
    const rb = find(b);
    if (ra !== rb) parent.set(rb, ra);
  };
  const controls = controlledLoads(devices, wires);
  const ownerOf = new Map<string, string>();
  for (const [s, loads] of controls) {
    for (const l of loads) {
      const other = ownerOf.get(l);
      if (other) union(other, s);
      else ownerOf.set(l, s);
    }
  }
  for (const w of wires) if (isSwitch.has(w.from) && isSwitch.has(w.to) && w.from !== w.to) union(w.from, w.to);
  const groups = new Map<string, string[]>();
  for (const s of switches) {
    const r = find(s);
    let g = groups.get(r);
    if (!g) groups.set(r, (g = []));
    g.push(s);
  }
  return [...groups.values()];
}

/**
 * The automatic "way" of every switch: 1 (single-pole) when it alone controls
 * its loads, 3 when two switches control them, and for three or more
 * switches the two farthest apart are 3-ways and the ones between are 4-ways
 * (how such a circuit is actually wired).
 */
export function switchWays(devices: CircuitDevice[], wires: CircuitWire[]): Map<string, 1 | 3 | 4> {
  const at = new Map(devices.map((d) => [d.id, d.at]));
  const out = new Map<string, 1 | 3 | 4>();
  for (const g of switchGroups(devices, wires)) {
    if (g.length === 1) {
      out.set(g[0], 1);
      continue;
    }
    if (g.length === 2) {
      out.set(g[0], 3);
      out.set(g[1], 3);
      continue;
    }
    let best: [string, string] = [g[0], g[1]];
    let bestD = -1;
    for (let i = 0; i < g.length; i++) {
      for (let j = i + 1; j < g.length; j++) {
        const a = at.get(g[i])!;
        const b = at.get(g[j])!;
        const d = Math.hypot(a.x - b.x, a.y - b.y);
        if (d > bestD + 1e-9) {
          bestD = d;
          best = [g[i], g[j]];
        }
      }
    }
    for (const s of g) out.set(s, s === best[0] || s === best[1] ? 3 : 4);
  }
  return out;
}

/** The switch symbol text: "S", "S3", "S4", with a D (dimmer) or T (timer) suffix. */
export function switchLabel(ways: number, mod?: 'D' | 'T'): string {
  return `S${ways > 1 ? ways : ''}${mod ?? ''}`;
}

/** Order loads for a daisy chain starting nearest `from` (greedy nearest neighbour). */
export function chainOrder<T extends { at: Vec2 }>(from: Vec2, loads: T[]): T[] {
  const left = [...loads];
  const out: T[] = [];
  let cur = from;
  while (left.length) {
    let bi = 0;
    let bd = Infinity;
    left.forEach((l, i) => {
      const d = Math.hypot(l.at.x - cur.x, l.at.y - cur.y);
      if (d < bd) {
        bd = d;
        bi = i;
      }
    });
    const next = left.splice(bi, 1)[0];
    out.push(next);
    cur = next.at;
  }
  return out;
}
