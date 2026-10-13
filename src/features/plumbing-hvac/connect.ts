// Build > Plumbing and HVAC > Connect Fixtures… and Connect Registers….
//
// Connect Fixtures routes hot and cold supply from the water heater (cold
// from the main shut-off when there is one) to every fixture on the floor
// (sink bases and vanities included), drains to a main stack with a vent
// header that ties every fixture's vent into the stack, and gas from the gas
// meter to gas-fired equipment and appliances. Connect Registers routes a
// rectangular supply trunk with round branches from the furnace or air
// handler to the supply registers, and a return trunk to the return grilles.
//
// Trunks run beside walls (interior walls first, never outside the house),
// crossing as few walls as they can; branches leave them square. The options
// are remembered per floor with a signature of what was connected: when a
// fixture, the equipment or a wall changes, the floor's auto-routed runs are
// routed again in the same undo step (see the normalizer in index.ts).

import type { App } from '../../core/app';
import { frame } from '../../core/drawing';
import { detectFaces, pointInPolygon, type Stretch, type Vec2 } from '../../core/geometry';
import { newId, type Level, type PlacedObject, type PlanData, type Wall } from '../../core/model';
import { catalog, wallKindOf, type Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { MEP_ITEMS } from './catalog';
import { fixtureUnits, gasUnit, objectPorts, portObjectId, type FixtureUnit, type GasUnit } from './fixtures';
import { isDuct, makeRun, moveRunEnd, planLength, type MepRun, type RunElevation, type RunKind } from './model';
import { chooseTrunk, legCoords, lineRoute, type CombRoute, type RouteWall } from './routing';
import { allRuns, ensureRuns } from './store';

export interface ConnectOptions {
  supply: boolean;
  drains: boolean;
  /** Vent header from every fixture to the stack, the stack through the roof. */
  vents?: boolean;
  /** Gas from the meter to gas-fired equipment and appliances. */
  gas?: boolean;
  /** Fixture unit key whose wall holds the stack, or 'auto'. */
  stack: string;
  route: RunElevation;
  replace: boolean;
}

export interface RegisterOptions {
  supply: boolean;
  returns: boolean;
  /** Trunk height: in the floor joists, in the ceiling, or 'auto' (where most registers are). */
  route: RunElevation | 'auto';
  replace: boolean;
}

/** Clearance of each system from the wall face it runs beside, and its shift off the median on open floor. */
const GAP = { hot: 3, cold: 6, gas: 9, drain: 13, vent: 17 };
const SHIFT = { hot: -3, cold: 3, gas: 8, drain: -9, vent: -14 };

/** Furnaces and air handlers: the equipment ducts start from. */
export const AIR_EQUIPMENT = new Set(['mep-gas-furnace', 'mep-air-handler']);

// ---------------------------------------------------------------------------
// Plan helpers (pure: PlanData in, runs out)

const levelOf = (d: PlanData, id: string): Level | undefined => d.levels.find((l) => l.id === id);
const objectsOn = (d: PlanData, levelId: string): PlacedObject[] => d.objects.filter((o) => o.levelId === levelId);
const elevationOf = (d: PlanData, id: string): number => levelOf(d, id)?.elevation ?? 0;

/** Objects of a role on the level, else on the nearest level below, else anywhere. */
function findNear(d: PlanData, level: Level, test: (o: PlacedObject) => boolean): PlacedObject | null {
  const levels = d.levels;
  const i = levels.findIndex((l) => l.id === level.id);
  const order = [level, ...levels.slice(0, Math.max(0, i)).reverse(), ...levels.slice(i + 1)];
  for (const l of order) {
    const hit = objectsOn(d, l.id).find(test);
    if (hit) return hit;
  }
  return null;
}

const isRole = (role: string) => (o: PlacedObject): boolean => MEP_ITEMS.get(o.catalogId)?.role === role;

/** Height above `level`'s floor of a point at `h` above `other` level's floor. */
function relHeight(d: PlanData, level: Level, other: string, h: number): number {
  return elevationOf(d, other) + h - level.elevation;
}

/** Fixture units (things that need water) on a level. */
export function fixtureUnitsOn(d: PlanData, levelId: string): FixtureUnit[] {
  return objectsOn(d, levelId).flatMap(fixtureUnits);
}

/** Gas connections on a level. */
export function gasUnitsOn(d: PlanData, levelId: string): GasUnit[] {
  return objectsOn(d, levelId)
    .map(gasUnit)
    .filter((g): g is GasUnit => !!g);
}

/**
 * A level's walls as routing lines, one per stretch between the walls
 * teeing into them (Chief keeps a wall whole at a T, so it can be exterior
 * along part of its length only); exterior lines know which way is outside.
 */
export function routeWalls(d: PlanData, levelId: string): RouteWall[] {
  const walls = d.walls.filter((w) => {
    if (w.levelId !== levelId) return false;
    const k = wallKindOf(w);
    return k.boundsRooms !== false && k.snapsObjects !== false;
  });
  if (!walls.length) return [];
  const { rooms, stretches } = detectFaces(walls);
  const inside = (p: Vec2): boolean => rooms.some((r) => pointInPolygon(p, r.center));
  const line = (w: Wall, a: Vec2, b: Vec2): RouteWall => {
    const L = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    const n = { x: -(b.y - a.y) / L, y: (b.x - a.x) / L };
    const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    const off = w.thickness / 2 + 3;
    const plus = inside({ x: mid.x + n.x * off, y: mid.y + n.y * off });
    const minus = inside({ x: mid.x - n.x * off, y: mid.y - n.y * off });
    const exterior = plus !== minus && wallKindOf(w).exterior !== false;
    return { a, b, half: w.thickness / 2, exterior, outside: exterior ? (plus ? { x: -n.x, y: -n.y } : n) : undefined };
  };
  const byWall = new Map<string, Stretch[]>();
  for (const st of stretches) byWall.set(st.wallId, [...(byWall.get(st.wallId) ?? []), st]);
  return walls.flatMap((w) => byWall.get(w.id)?.map((st) => line(w, st.a, st.b)) ?? [line(w, w.a, w.b)]);
}

/** Where a service comes in: just inside the exterior wall nearest p, or null. */
function entryPoint(walls: RouteWall[], p: Vec2): Vec2 | null {
  let best: Vec2 | null = null;
  let bestD = Infinity;
  for (const w of walls) {
    if (!w.exterior) continue;
    const abx = w.b.x - w.a.x;
    const aby = w.b.y - w.a.y;
    const l2 = abx * abx + aby * aby;
    const t = l2 < 1e-9 ? 0 : Math.max(0.1, Math.min(0.9, ((p.x - w.a.x) * abx + (p.y - w.a.y) * aby) / l2));
    const out = w.outside ?? { x: 0, y: 0 };
    const q = { x: w.a.x + abx * t - out.x * (w.half + 2), y: w.a.y + aby * t - out.y * (w.half + 2) };
    const dd = Math.hypot(q.x - p.x, q.y - p.y);
    if (dd < bestD) {
      bestD = dd;
      best = { x: Math.round(q.x * 4) / 4, y: Math.round(q.y * 4) / 4 };
    }
  }
  return best;
}

/** Does a polyline pass within 0.75" of p anywhere but its first point? */
function passesNear(pts: Vec2[], p: Vec2): boolean {
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    const abx = b.x - a.x;
    const aby = b.y - a.y;
    const l2 = abx * abx + aby * aby;
    const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / l2));
    if (i === 1 && t < 1e-6) continue;
    if (Math.hypot(a.x + abx * t - p.x, a.y + aby * t - p.y) < 0.75) return true;
  }
  return false;
}

function sameXY(a: Vec2, b: Vec2): boolean {
  return Math.hypot(a.x - b.x, a.y - b.y) < 0.5;
}

/** The stack goes behind the fixture with the biggest drain (a toilet), nearest the middle of the group. */
function autoStack(us: FixtureUnit[]): FixtureUnit {
  const cx = us.reduce((s, u) => s + u.ports.drain!.x, 0) / us.length;
  const cy = us.reduce((s, u) => s + u.ports.drain!.y, 0) / us.length;
  const dc = (u: FixtureUnit): number => Math.hypot(u.ports.drain!.x - cx, u.ports.drain!.y - cy);
  return [...us].sort((a, b) => b.prof.drainSize - a.prof.drainSize || dc(a) - dc(b))[0];
}

/** Gas main size for a number of appliances. */
const gasMain = (n: number): number => (n > 4 ? 1 : 0.75);

// ---------------------------------------------------------------------------
// Connect Fixtures

/** Compute the runs Connect Fixtures would add on a level (pure: reads only `d`). */
export function planFixtureRuns(d: PlanData, levelId: string, opts: ConnectOptions): { runs: MepRun[]; notes: string[] } {
  const level = levelOf(d, levelId);
  const runs: MepRun[] = [];
  const notes: string[] = [];
  if (!level) return { runs, notes };
  const units = fixtureUnitsOn(d, levelId);
  const walls = routeWalls(d, levelId);
  const add = (kind: RunKind, pts: Vec2[], extra: Partial<MepRun>): void => {
    if (pts.length < 2) return;
    runs.push(makeRun(newId('run'), level.id, kind, pts, { auto: true, ...extra }));
  };
  const route = opts.route;
  /** Mains from `source` (riser at the source when given) and a branch with a riser to each target. */
  const lay = (kind: RunKind, comb: CombRoute, source: Vec2, main: Partial<MepRun>, sourceRise: number | undefined, branch: (i: number) => Partial<MepRun>): void => {
    comb.mains.forEach((pts, i) => add(kind, pts, { ...main, ...(i === 0 && sourceRise !== undefined && sameXY(pts[0], source) ? { riseStart: sourceRise } : {}) }));
    comb.branches.forEach((b) => add(kind, b.pts, branch(b.target)));
  };

  if (opts.supply) {
    const heater = findNear(d, level, isRole('water-heater'));
    const shutoff = findNear(d, level, (o) => o.catalogId === 'mep-main-shutoff');
    const hot = units.filter((u) => u.prof.hot);
    const cold = units.filter((u) => u.prof.cold);
    if (!heater && hot.length) notes.push('No water heater found: hot water was not routed.');
    if (heater) {
      const local = frame({ x: heater.x, y: heater.y }, heater.rotation, !!heater.mirrored);
      const r = Math.min(heater.width, heater.depth) / 2;
      const top = relHeight(d, level, heater.levelId, heater.elevation + heater.height * 0.9);
      const q4 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 });
      const hotOut = q4(local({ x: r * 0.62, y: -r * 0.2 }));
      const coldIn = q4(local({ x: -r * 0.62, y: -r * 0.2 }));
      // Cold feeds the heater too when it comes from the main shut-off.
      const coldPorts = cold.map((u) => ({ p: u.ports.cold!, rise: u.prof.supplyHeight, size: u.prof.supplySize }));
      if (shutoff) coldPorts.push({ p: coldIn, rise: top, size: 0.75 });
      // Hot and cold share one line (side by side), chosen for the whole group.
      const all = [...hot.map((u) => u.ports.hot!), ...coldPorts.map((c) => c.p)];
      if (all.length) {
        const line = chooseTrunk({ x: heater.x, y: heater.y }, all, walls, { gap: GAP.cold });
        let hotLegs: number[] = [];
        if (hot.length) {
          const targets = hot.map((u) => u.ports.hot!);
          let comb = lineRoute(hotOut, targets, line, GAP.hot, SHIFT.hot, walls);
          if (comb.mains[0] && passesNear(comb.mains[0], coldIn)) {
            // The hot lead would run over the cold connection: step it out a few inches first.
            const h = comb.axis === 'h';
            const across = h ? hotOut.y : hotOut.x;
            const k = (Math.sign(across - comb.at) || 1) * 4;
            const start = h ? { x: hotOut.x, y: hotOut.y + k } : { x: hotOut.x + k, y: hotOut.y };
            const moved = lineRoute(start, targets, line, GAP.hot, SHIFT.hot, walls);
            if (moved.mains[0] && sameXY(moved.mains[0][0], start)) {
              moved.mains[0] = [hotOut, ...moved.mains[0]];
              comb = moved;
            }
          }
          lay('hot', comb, hotOut, { size: 0.75, elevation: route }, top, (i) => ({ size: hot[i].prof.supplySize, elevation: route, riseEnd: hot[i].prof.supplyHeight }));
          hotLegs = legCoords(comb);
        }
        if (coldPorts.length) {
          const source = shutoff ? { x: shutoff.x, y: shutoff.y } : coldIn;
          const sourceRise = shutoff ? relHeight(d, level, shutoff.levelId, shutoff.elevation + shutoff.height / 2) : top;
          // Cold branches never lie on top of hot ones (a tub's hot and cold line up along its wall).
          const comb = lineRoute(source, coldPorts.map((c) => c.p), line, GAP.cold, SHIFT.cold, walls, hotLegs);
          lay('cold', comb, source, { size: 0.75, elevation: route }, sourceRise, (i) => ({ size: coldPorts[i].size, elevation: route, riseEnd: coldPorts[i].rise }));
        }
      }
    } else if (shutoff && cold.length) {
      const source = { x: shutoff.x, y: shutoff.y };
      const ports = cold.map((u) => u.ports.cold!);
      const line = chooseTrunk(source, ports, walls, { gap: GAP.cold });
      const comb = lineRoute(source, ports, line, GAP.cold, SHIFT.cold, walls);
      const rise = relHeight(d, level, shutoff.levelId, shutoff.elevation + shutoff.height / 2);
      lay('cold', comb, source, { size: 0.75, elevation: route }, rise, (i) => ({ size: cold[i].prof.supplySize, elevation: route, riseEnd: cold[i].prof.supplyHeight }));
    } else if (cold.length) notes.push('No water heater or main shut-off found: supply was not routed.');
  }

  if (opts.drains) {
    const drained = units.filter((u) => u.prof.drain);
    if (drained.length) {
      const stackU = drained.find((u) => u.key === opts.stack) ?? autoStack(drained);
      // The stack stands in the wall behind its fixture.
      const stack = stackU.vent;
      const ports = drained.map((u) => u.ports.drain!);
      const line = chooseTrunk(stack, ports, walls, { gap: GAP.drain });
      const comb = lineRoute(stack, ports, line, GAP.drain, SHIFT.drain, walls);
      const mainSize = Math.max(2, ...drained.map((u) => u.prof.drainSize));
      // Drains always run in the floor framing, falling toward the stack, which drops to the building drain.
      comb.mains.forEach((pts, i) =>
        add('drain', [...pts].reverse(), { size: mainSize, elevation: 'joists', slope: 0.25, ...(i === 0 && sameXY(pts[0], stack) ? { riseEnd: -(level.floorThickness + 12) } : {}) }),
      );
      comb.branches.forEach((b) => {
        const u = drained[b.target];
        add('drain', [...b.pts].reverse(), { size: u.prof.drainSize, elevation: 'joists', slope: 0.25, riseStart: u.prof.drainHeight });
      });
      if (opts.vents) {
        // Each fixture's vent rises in the wall behind it to a header in the ceiling; the
        // header ties into the stack, which carries on up through the roof (or the floor above).
        const above = d.levels[d.levels.findIndex((l) => l.id === level.id) + 1];
        const through = above ? above.elevation - level.elevation + above.height : level.height + 48;
        const vented = drained.filter((u) => u.prof.vented && !sameXY(u.vent, stack));
        const seen = new Set<string>();
        const vents = vented.filter((u) => {
          const k = `${u.vent.x},${u.vent.y}`;
          if (seen.has(k)) return false;
          seen.add(k);
          return true;
        });
        if (vents.length) {
          const vline = chooseTrunk(stack, vents.map((u) => u.vent), walls, { gap: GAP.vent });
          const vcomb = lineRoute(stack, vents.map((u) => u.vent), vline, GAP.vent, SHIFT.vent, walls);
          lay('vent', vcomb, stack, { size: 2, elevation: 'ceiling' }, through, (i) => ({ size: vents[i].prof.drainSize >= 3 ? 2 : 1.5, elevation: 'ceiling', riseEnd: vents[i].prof.drainHeight }));
        }
      }
    }
  }

  if (opts.gas) {
    const gas = gasUnitsOn(d, levelId);
    if (gas.length) {
      const meter = findNear(d, level, (o) => o.catalogId === 'mep-gas-meter');
      const main = gas.find((g) => MEP_ITEMS.has(g.o.catalogId)) ?? gas[0];
      let source: Vec2;
      let rise: number | undefined;
      if (meter) {
        source = { x: meter.x, y: meter.y };
        rise = relHeight(d, level, meter.levelId, meter.elevation + meter.height / 2);
      } else {
        source = entryPoint(walls, main.port) ?? main.port;
        notes.push('No gas meter placed: the gas service enters at the nearest exterior wall.');
      }
      const ports = gas.map((g) => g.port);
      const line = chooseTrunk(source, ports, walls, { gap: GAP.gas });
      const comb = lineRoute(source, ports, line, GAP.gas, SHIFT.gas, walls);
      lay('gas', comb, source, { size: gasMain(gas.length), elevation: route }, rise, (i) => ({ size: gas[i].gas.size, elevation: route, riseEnd: gas[i].gas.height }));
    }
  }
  return { runs, notes };
}

/** Compute the runs Connect Fixtures would add (reads the app's plan). */
export function planConnections(app: App, level: Level, opts: ConnectOptions): { runs: MepRun[]; notes: string[] } {
  return planFixtureRuns(app.store.data, level.id, opts);
}

// ---------------------------------------------------------------------------
// Connect Registers

const cfmOf = (o: PlacedObject, fallback: number): number => {
  const v = Number(o.props?.cfm ?? catalog.get(o.catalogId)?.defaultProps?.cfm);
  return Number.isFinite(v) && v > 0 ? v : fallback;
};

/** Round branch diameter for an airflow. */
export function branchDiameter(cfm: number): number {
  return cfm <= 60 ? 5 : cfm <= 110 ? 6 : cfm <= 160 ? 7 : cfm <= 220 ? 8 : cfm <= 350 ? 10 : 12;
}

/** Rectangular trunk width (8" high) for a total airflow. */
export function trunkWidth(cfm: number): number {
  return Math.max(10, Math.min(30, Math.ceil((8 + cfm / 60) / 2) * 2));
}

/** Where a register's duct connects and its height above the floor. */
function registerPort(o: PlacedObject, ceilingHeight: number): { p: Vec2; h: number; ceiling: boolean } {
  const mount = catalog.get(o.catalogId)?.mount;
  if (mount === 'wall') {
    const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
    const p = local({ x: 0, y: -o.depth / 2 });
    return { p: { x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 }, h: o.elevation + o.height / 2, ceiling: o.elevation + o.height / 2 > 48 };
  }
  if (mount === 'ceiling') return { p: { x: o.x, y: o.y }, h: ceilingHeight, ceiling: true };
  return { p: { x: o.x, y: o.y }, h: o.elevation, ceiling: false };
}

/** Compute the ducts Connect Registers would add on a level (pure: reads only `d`). */
export function planRegisterRuns(d: PlanData, levelId: string, opts: RegisterOptions): { runs: MepRun[]; notes: string[] } {
  const level = levelOf(d, levelId);
  const runs: MepRun[] = [];
  const notes: string[] = [];
  if (!level) return { runs, notes };
  const objs = objectsOn(d, levelId);
  const supplies = opts.supply ? objs.filter(isRole('supply-register')) : [];
  const returns = opts.returns ? objs.filter(isRole('return-grille')) : [];
  if (!supplies.length && !returns.length) return { runs, notes };
  const unit = findNear(d, level, (o) => AIR_EQUIPMENT.has(o.catalogId));
  if (!unit) {
    notes.push('No furnace or air handler found: place one from the Library under Mechanical > HVAC.');
    return { runs, notes };
  }
  const walls = routeWalls(d, levelId);
  const ports = [...supplies, ...returns].map((o) => registerPort(o, level.height));
  const route: RunElevation = opts.route === 'auto' ? (ports.filter((p) => p.ceiling).length * 2 >= ports.length ? 'ceiling' : 'joists') : opts.route;
  const local = frame({ x: unit.x, y: unit.y }, unit.rotation, !!unit.mirrored);
  const r4 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 });
  const add = (kind: RunKind, pts: Vec2[], extra: Partial<MepRun>): void => {
    if (pts.length < 2) return;
    runs.push(makeRun(newId('run'), level.id, kind, pts, { auto: true, elevation: route, ...extra }));
  };
  const system = (kind: 'supply-duct' | 'return-duct', objsOf: PlacedObject[], out: Vec2, outRise: number, fallbackCfm: number, side: number): void => {
    if (!objsOf.length) return;
    const regs = objsOf.map((o) => ({ ...registerPort(o, level.height), cfm: cfmOf(o, fallbackCfm) }));
    const total = regs.reduce((s, x) => s + x.cfm, 0);
    const w = trunkWidth(total);
    const gap = w / 2 + 3;
    const line = chooseTrunk(out, regs.map((x) => x.p), walls, { gap });
    const comb = lineRoute(out, regs.map((x) => x.p), line, gap, side * (w / 2 + 6), walls);
    comb.mains.forEach((pts, i) =>
      add(kind, pts, { size: 8, shape: 'rect', ductWidth: w, ductHeight: 8, ...(i === 0 && sameXY(pts[0], out) ? { riseStart: outRise } : {}) }),
    );
    comb.branches.forEach((b) => add(kind, b.pts, { size: branchDiameter(regs[b.target].cfm), shape: 'round', riseEnd: regs[b.target].h }));
  };
  // Supply leaves the top of the unit; the return enters at its base.
  system('supply-duct', supplies, r4(local({ x: 0, y: -unit.depth / 4 })), relHeight(d, level, unit.levelId, unit.elevation + unit.height), 100, -1);
  system('return-duct', returns, r4(local({ x: 0, y: unit.depth / 4 })), relHeight(d, level, unit.levelId, unit.elevation + Math.min(12, unit.height / 4)), 400, 1);
  return { runs, notes };
}

// ---------------------------------------------------------------------------
// Following fixtures: signatures of what auto-routed runs were routed to

const objSig = (o: PlacedObject): string =>
  `${o.id},${o.catalogId},${o.levelId},${o.x},${o.y},${o.rotation},${o.width},${o.depth},${o.height},${o.elevation},${o.mirrored ? 1 : 0},${o.props ? JSON.stringify(o.props) : ''}`;

function baseSig(d: PlanData, levelId: string): string {
  const levels = d.levels.map((l) => `${l.id},${l.elevation},${l.height},${l.floorThickness}`).join(';');
  const walls = d.walls
    .filter((w) => w.levelId === levelId)
    .map((w) => `${w.id},${w.a.x},${w.a.y},${w.b.x},${w.b.y},${w.thickness},${w.kind ?? ''}`)
    .join(';');
  return `${levels}|${walls}`;
}

/** A short hash of a long signature (53-bit, cyrb53), so plans store a few characters per floor. */
export function hashText(s: string): string {
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 2654435761);
    h2 = Math.imul(h2 ^ c, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36);
}

/** Everything Connect Fixtures' runs on a level depend on (hashed). */
export function plumbingSignature(d: PlanData, levelId: string): string {
  const sources = new Set(['mep-main-shutoff', 'mep-gas-meter']);
  const objs = d.objects.filter((o) => (o.levelId === levelId && (fixtureUnits(o).length > 0 || !!gasUnit(o))) || sources.has(o.catalogId) || MEP_ITEMS.get(o.catalogId)?.role === 'water-heater');
  return hashText(`${baseSig(d, levelId)}|${objs.map(objSig).join(';')}`);
}

/** Everything Connect Registers' ducts on a level depend on (hashed). */
export function hvacSignature(d: PlanData, levelId: string): string {
  const objs = d.objects.filter((o) => {
    const role = MEP_ITEMS.get(o.catalogId)?.role;
    return (o.levelId === levelId && (role === 'supply-register' || role === 'return-grille')) || AIR_EQUIPMENT.has(o.catalogId);
  });
  return hashText(`${baseSig(d, levelId)}|${objs.map(objSig).join(';')}`);
}

export type AutoFamily = 'plumbing' | 'hvac';
const familyOf = (r: MepRun): AutoFamily => (isDuct(r) ? 'hvac' : 'plumbing');
const autoOf = (levelId: string, fam: AutoFamily) => (r: MepRun): boolean => !!r.auto && r.levelId === levelId && familyOf(r) === fam;

/**
 * Normalizer: route a floor's auto-routed runs again when what they were
 * routed to has changed (a fixture moved, a wall moved, a register added),
 * and forget floors whose auto-routed runs are all gone.
 */
export function followFixtures(d: PlanData): void {
  const auto = d.mepAuto;
  if (!auto) return;
  for (const levelId of Object.keys(auto)) {
    const st = auto[levelId];
    if (!levelOf(d, levelId) || !st) {
      delete auto[levelId];
      continue;
    }
    for (const fam of ['plumbing', 'hvac'] as const) {
      const s = st[fam];
      if (!s) continue;
      const mine = autoOf(levelId, fam);
      if (!(d.mepRuns ?? []).some(mine)) {
        delete st[fam];
        continue;
      }
      const sig = fam === 'plumbing' ? plumbingSignature(d, levelId) : hvacSignature(d, levelId);
      if (sig === s.sig) continue;
      const { runs } = fam === 'plumbing' ? planFixtureRuns(d, levelId, s.opts as unknown as ConnectOptions) : planRegisterRuns(d, levelId, s.opts as unknown as RegisterOptions);
      d.mepRuns = [...(d.mepRuns ?? []).filter((r) => !mine(r)), ...runs];
      s.sig = sig;
    }
    if (!st.plumbing && !st.hvac) delete auto[levelId];
  }
  if (!Object.keys(auto).length) delete d.mepAuto;
}

/**
 * Normalizer: the ends of drawn runs that were attached to a fixture
 * connection follow it when the fixture moves (the leg next to the end
 * stays square); an end whose fixture or connection is gone lets go.
 */
export function followAttachments(d: PlanData): void {
  const runs = d.mepRuns;
  if (!runs?.some((r) => r.startAt || r.endAt)) return;
  const portsOf = new Map<string, Map<string, Vec2> | null>();
  const port = (key: string, levelId: string): Vec2 | null => {
    const id = portObjectId(key);
    let ports = portsOf.get(id);
    if (ports === undefined) {
      const o = d.objects.find((x) => x.id === id);
      ports = o ? new Map(objectPorts(o).map((p) => [p.key, p.p])) : null;
      if (o && o.levelId !== levelId) ports = null;
      portsOf.set(id, ports);
    }
    return ports?.get(key) ?? null;
  };
  for (const r of runs) {
    for (const end of ['startAt', 'endAt'] as const) {
      const key = r[end];
      if (!key) continue;
      const q = port(key, r.levelId);
      if (!q) {
        delete r[end];
        continue;
      }
      const atStart = end === 'startAt';
      const cur = atStart ? r.pts[0] : r.pts[r.pts.length - 1];
      if (cur && Math.hypot(cur.x - q.x, cur.y - q.y) > 0.01) r.pts = moveRunEnd(r.pts, atStart, q);
    }
  }
}

/** Store auto-routed runs and remember how they were made (call inside a commit). */
function commitAuto(d: PlanData, levelId: string, fam: AutoFamily, runs: MepRun[], opts: ConnectOptions | RegisterOptions): void {
  const list = ensureRuns(d);
  d.mepRuns = opts.replace ? list.filter((x) => !autoOf(levelId, fam)(x)) : list;
  ensureRuns(d).push(...runs);
  const auto = (d.mepAuto ??= {});
  const st = (auto[levelId] ??= {});
  st[fam] = { opts: { ...opts } as unknown as Record<string, unknown>, sig: fam === 'plumbing' ? plumbingSignature(d, levelId) : hvacSignature(d, levelId) };
}

// ---------------------------------------------------------------------------
// Dialogs

const connectOpts: ConnectOptions = { supply: true, drains: true, vents: true, gas: true, stack: 'auto', route: 'joists', replace: true };

const lengths = (runs: MepRun[], kinds: [RunKind, string][]): string[] =>
  kinds
    .map(([k, label]) => [runs.filter((x) => x.kind === k).reduce((s, x) => s + planLength(x.pts), 0), label] as const)
    .filter(([L]) => L > 0)
    .map(([L, label]) => `${formatLength(L)} ${label}`);

export async function connectFixtures(app: App): Promise<void> {
  const level = app.level();
  const d = app.store.data;
  const units = fixtureUnitsOn(d, level.id);
  const gas = gasUnitsOn(d, level.id);
  if (!units.length && !gas.length) {
    await app.ui.dialog({
      title: 'Connect Fixtures',
      body: `There are no plumbing fixtures on ${level.name}.\n\nPlace sinks, toilets, tubs, showers, sink base or vanity cabinets, a washer box or appliances from the Library (Plumbing, Appliances, Cabinets, Mechanical > Plumbing), and a water heater, then run Connect Fixtures again.`,
    });
    return;
  }
  const opts = connectOpts;
  if (!units.some((u) => u.key === opts.stack)) opts.stack = 'auto';
  const counts = new Map<string, number>();
  for (const u of units) counts.set(u.name, (counts.get(u.name) ?? 0) + 1);
  const summary = [...counts].map(([n, c]) => (c > 1 ? `${c} × ${n}` : n)).join(', ') || 'None';
  const heater = findNear(d, level, isRole('water-heater'));
  const meter = findNear(d, level, (o) => o.catalogId === 'mep-gas-meter');
  const drained = units.filter((u) => u.prof.drain);
  const fields: Field[] = [
    { kind: 'info', label: 'Fixtures', value: summary },
    { kind: 'info', label: 'Water heater', value: heater ? `${catalog.get(heater.catalogId)?.name ?? 'Water heater'} (${levelOf(d, heater.levelId)?.name ?? ''})` : 'None — place one from Mechanical > Plumbing' },
    { kind: 'checkbox', label: 'Hot & cold supply', value: opts.supply, set: (v) => (opts.supply = v) },
    {
      kind: 'select',
      label: 'Supply and gas runs',
      value: opts.route,
      options: [
        { value: 'joists', label: 'In floor joists' },
        { value: 'ceiling', label: 'In ceiling below the next floor' },
      ],
      set: (v) => (opts.route = v as RunElevation),
    },
    { kind: 'checkbox', label: 'Drains to main stack', value: opts.drains, set: (v) => (opts.drains = v) },
    { kind: 'checkbox', label: 'Vents to the stack', value: opts.vents !== false, set: (v) => (opts.vents = v) },
    {
      kind: 'select',
      label: 'Stack behind',
      value: opts.stack,
      options: [{ value: 'auto', label: 'Automatic (largest drain)' }, ...drained.map((u, i) => ({ value: u.key, label: `${u.name} #${i + 1} (${formatLength(u.o.x)}, ${formatLength(u.o.y)})` }))],
      set: (v) => (opts.stack = v),
    },
  ];
  if (gas.length) {
    fields.push(
      { kind: 'info', label: 'Gas appliances', value: gas.map((g) => g.name).join(', ') },
      { kind: 'checkbox', label: meter ? 'Gas from the meter' : 'Gas (enters at the nearest exterior wall)', value: opts.gas !== false, set: (v) => (opts.gas = v) },
    );
  }
  fields.push(
    { kind: 'checkbox', label: 'Replace earlier auto-routed pipes on this floor', value: opts.replace, set: (v) => (opts.replace = v) },
    { kind: 'info', label: 'Note', value: 'Pipes run beside walls where they can, and are routed again when a connected fixture or a wall moves.' },
  );
  const r = await app.ui.dialog({
    title: `Connect Fixtures — ${level.name}`,
    width: '500px',
    sections: [{ title: 'Routing', fields }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Connect', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const run: ConnectOptions = { ...opts, gas: gas.length ? opts.gas : false };
  if (!run.supply && !run.drains && !run.gas) return;
  const { runs, notes } = planFixtureRuns(app.store.data, level.id, run);
  if (!runs.length) {
    app.ui.toast(notes[0] ?? 'Nothing to connect.', 'error');
    return;
  }
  app.store.commit((dd) => commitAuto(dd, level.id, 'plumbing', runs, run));
  const parts = lengths(runs, [
    ['hot', 'hot water'],
    ['cold', 'cold water'],
    ['drain', 'drain'],
    ['vent', 'vent'],
    ['gas', 'gas'],
  ]);
  const n = new Set([...units.map((u) => u.o.id), ...gas.map((g) => g.o.id)]).size;
  app.ui.toast(`Connected ${n} fixture${n === 1 ? '' : 's'}: ${parts.join(', ')}.${notes.length ? ` ${notes.join(' ')}` : ''}`, notes.length ? 'info' : 'success');
}

const registerOpts: RegisterOptions = { supply: true, returns: true, route: 'auto', replace: true };

export async function connectRegisters(app: App): Promise<void> {
  const level = app.level();
  const d = app.store.data;
  const objs = objectsOn(d, level.id);
  const supplies = objs.filter(isRole('supply-register'));
  const returns = objs.filter(isRole('return-grille'));
  if (!supplies.length && !returns.length) {
    await app.ui.dialog({
      title: 'Connect Registers',
      body: `There are no supply registers or return grilles on ${level.name}.\n\nPlace them and a furnace or air handler from the Library under Mechanical > HVAC, then run Connect Registers again.`,
    });
    return;
  }
  const unit = findNear(d, level, (o) => AIR_EQUIPMENT.has(o.catalogId));
  const opts = registerOpts;
  const fields: Field[] = [
    { kind: 'info', label: 'Registers', value: `${supplies.length} supply, ${returns.length} return` },
    { kind: 'info', label: 'Equipment', value: unit ? `${catalog.get(unit.catalogId)?.name ?? 'Air handler'} (${levelOf(d, unit.levelId)?.name ?? ''})` : 'None — place a furnace or air handler from Mechanical > HVAC' },
    { kind: 'checkbox', label: 'Supply ducts', value: opts.supply, set: (v) => (opts.supply = v) },
    { kind: 'checkbox', label: 'Return ducts', value: opts.returns, set: (v) => (opts.returns = v) },
    {
      kind: 'select',
      label: 'Trunks',
      value: opts.route,
      options: [
        { value: 'auto', label: 'Automatic (where most registers are)' },
        { value: 'ceiling', label: 'In the ceiling' },
        { value: 'joists', label: 'In floor joists' },
      ],
      set: (v) => (opts.route = v as RegisterOptions['route']),
    },
    { kind: 'checkbox', label: 'Replace earlier auto-routed ducts on this floor', value: opts.replace, set: (v) => (opts.replace = v) },
    { kind: 'info', label: 'Note', value: 'Trunks run beside walls where they can; ducts are routed again when a register, the equipment or a wall moves.' },
  ];
  const r = await app.ui.dialog({
    title: `Connect Registers — ${level.name}`,
    width: '480px',
    sections: [{ title: 'Routing', fields }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Connect', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const { runs, notes } = planRegisterRuns(app.store.data, level.id, opts);
  if (!runs.length) {
    app.ui.toast(notes[0] ?? 'Nothing to connect.', 'error');
    return;
  }
  app.store.commit((dd) => commitAuto(dd, level.id, 'hvac', runs, { ...opts }));
  const parts = lengths(runs, [
    ['supply-duct', 'supply duct'],
    ['return-duct', 'return duct'],
  ]);
  app.ui.toast(`Connected ${supplies.length + returns.length} register${supplies.length + returns.length === 1 ? '' : 's'}: ${parts.join(', ')}.${notes.length ? ` ${notes.join(' ')}` : ''}`, 'success');
}

/** Auto-routed runs on a level. */
export function autoRunsOn(app: App, levelId: string): MepRun[] {
  return allRuns(app).filter((r) => r.auto && r.levelId === levelId);
}
