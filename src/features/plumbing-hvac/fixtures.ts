// Plumbing connections of placed library objects. A fixture "unit" is one
// thing that needs water: a toilet, a tub, a pedestal sink, the sink in a
// sink base or island, each bowl of a vanity (a double vanity is two
// lavatories). Each unit has hot/cold/drain connection points and a vent
// tie-in in the wall behind it. Gas-fired equipment and appliances (gas water
// heaters, furnaces, boilers, gas ranges, cooktops, dryers, fireplaces) have
// a gas connection.

import { frame } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { catalog } from '../../core/registry';
import { sinkLayout } from '../cabinets/shapes';
import { isCabinet } from '../cabinets/spec';
import { MEP_ITEMS } from './catalog';
import type { RunSystem } from './model';
import { fixtureProfile, gasProfile, KITCHEN_SINK, LAVATORY, type FixtureProfile, type GasProfile } from './routing';

export interface FixturePorts {
  hot?: Vec2;
  cold?: Vec2;
  drain?: Vec2;
}

export interface FixtureUnit {
  /** The object id, or `<id>#<n>` for the n-th bowl of a multi-bowl vanity. */
  key: string;
  o: PlacedObject;
  prof: FixtureProfile;
  ports: FixturePorts;
  /** Where the vent rises, in the wall behind the fixture. */
  vent: Vec2;
  name: string;
}

export interface GasUnit {
  key: string;
  o: PlacedObject;
  gas: GasProfile;
  port: Vec2;
  name: string;
}

const round = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 });

/**
 * Where a fixture's hot (left), cold (right) and drain connect, in plan
 * coordinates. `cx` is the connection's offset across the width (a vanity
 * bowl); `backY` the local y of the supplies (default 2" in from the back).
 */
export function fixturePorts(o: PlacedObject, prof: FixtureProfile, cx = 0, backY?: number): FixturePorts {
  const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const back = -o.depth / 2;
  const supplyY = backY ?? back + Math.min(2, o.depth / 2);
  const drainY = backY !== undefined ? backY + 1 : back + Math.min(prof.drainFromBack, o.depth / 2);
  const off = Math.min(4, o.width / 3);
  const out: FixturePorts = {};
  if (prof.hot) out.hot = round(local({ x: cx + (prof.cold ? -off : 0), y: supplyY }));
  if (prof.cold) out.cold = round(local({ x: cx + (prof.hot ? off : 0), y: supplyY }));
  if (prof.drain) out.drain = round(local({ x: cx, y: drainY }));
  return out;
}

function unit(o: PlacedObject, prof: FixtureProfile, cx: number, key: string, name: string, backY?: number): FixtureUnit {
  const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const ventY = backY !== undefined ? backY - 2 : -o.depth / 2 - 2;
  return { key, o, prof, ports: fixturePorts(o, prof, cx, backY), vent: round(local({ x: cx, y: ventY })), name };
}

/** The fixture units of a placed object (none when it has no water connections). */
export function fixtureUnits(o: PlacedObject): FixtureUnit[] {
  const item = catalog.get(o.catalogId);
  if (!item) return [];
  const info = MEP_ITEMS.get(item.id);
  if (info && info.role !== 'plumbing-fixture') return [];
  const base = o.label || item.name;
  if (isCabinet(o)) {
    // Sink bases, island sinks and vanities: connections line up with the bowls.
    const s = sinkLayout(o);
    if (!s || !s.bowls.length) return [];
    const bowlBack = Math.min(...s.bowls.map((b) => b.cy - b.l / 2));
    const backY = Math.max(-o.depth / 2 + 2, bowlBack - 4);
    if (s.kind === 'kitchen') {
      // One trap and one faucet per kitchen sink (double bowls share a continuous waste).
      const cx = s.faucets[0]?.x ?? s.bowls.reduce((a, b) => a + b.cx, 0) / s.bowls.length;
      return [unit(o, KITCHEN_SINK, cx, o.id, `Kitchen Sink (${base})`, backY)];
    }
    return s.bowls.map((b, i) => unit(o, LAVATORY, b.cx, s.bowls.length > 1 ? `${o.id}#${i + 1}` : o.id, `Lavatory (${base})`, backY));
  }
  const prof = fixtureProfile(item);
  if (!prof || (!prof.hot && !prof.cold && !prof.drain)) return [];
  return [unit(o, prof, 0, o.id, base)];
}

/** The gas connection of a placed object, or null. */
export function gasUnit(o: PlacedObject): GasUnit | null {
  const item = catalog.get(o.catalogId);
  if (!item) return null;
  const fuel = o.props?.fuel ?? item.defaultProps?.fuel;
  const g = gasProfile(item, fuel);
  if (!g) return null;
  const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  // At the back, right of centre (clear of the water connections).
  const port = round(local({ x: Math.min(o.width / 4, 6), y: -o.depth / 2 + Math.min(2, o.depth / 2) }));
  return { key: o.id, o, gas: { ...g, height: Math.max(g.height, o.elevation) }, port, name: o.label || item.name };
}

/** A connection point a pipe can be drawn to, keyed `<fixture unit>|<port>`. */
export interface ObjectPort {
  key: string;
  p: Vec2;
  system: RunSystem;
}

/**
 * Every connection point of an object: hot, cold, drain and vent of each
 * fixture unit, gas, and a water heater's hot outlet and cold inlet.
 */
export function objectPorts(o: PlacedObject): ObjectPort[] {
  const out: ObjectPort[] = [];
  for (const u of fixtureUnits(o)) {
    if (u.ports.hot) out.push({ key: `${u.key}|hot`, p: u.ports.hot, system: 'hot' });
    if (u.ports.cold) out.push({ key: `${u.key}|cold`, p: u.ports.cold, system: 'cold' });
    if (u.ports.drain) {
      out.push({ key: `${u.key}|drain`, p: u.ports.drain, system: 'dwv' });
      if (u.prof.vented) out.push({ key: `${u.key}|vent`, p: u.vent, system: 'dwv' });
    }
  }
  const gas = gasUnit(o);
  if (gas) out.push({ key: `${o.id}|gas`, p: gas.port, system: 'gas' });
  if (MEP_ITEMS.get(o.catalogId)?.role === 'water-heater') {
    const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
    const r = Math.min(o.width, o.depth) / 2;
    out.push({ key: `${o.id}|wh-hot`, p: round(local({ x: r * 0.62, y: -r * 0.2 })), system: 'hot' });
    out.push({ key: `${o.id}|wh-cold`, p: round(local({ x: -r * 0.62, y: -r * 0.2 })), system: 'cold' });
  }
  return out;
}

/** The object id of a port key (`<id>|port` or `<id>#2|port`). */
export const portObjectId = (key: string): string => key.split('|')[0].split('#')[0];

/** Does the object need water or gas (it belongs in the Plumbing Fixture Schedule)? */
export function hasPlumbing(o: PlacedObject): boolean {
  return fixtureUnits(o).length > 0 || !!gasUnit(o);
}
