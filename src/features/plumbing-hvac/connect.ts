// Build > Plumbing > Connect Fixtures…: route hot and cold supply from the
// water heater (cold from the main shut-off when there is one) to the
// plumbing fixtures on the current floor, and drains from each fixture to a
// main stack, with simple orthogonal trunk-and-branch layouts at joist level.

import type { App } from '../../core/app';
import { frame } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId, type Level, type PlacedObject } from '../../core/model';
import { catalog, type Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { MEP_ITEMS } from './catalog';
import { makeRun, planLength, type MepRun, type RunElevation, type RunKind } from './model';
import { combRoute, type FixtureProfile } from './routing';
import { allRuns, ensureRuns, fixturePorts, profileOf } from './store';

interface Fixture {
  o: PlacedObject;
  prof: FixtureProfile;
  name: string;
}

export interface ConnectOptions {
  supply: boolean;
  drains: boolean;
  /** Fixture id whose wall holds the stack, or 'auto'. */
  stack: string;
  route: RunElevation;
  replace: boolean;
}

/** Objects of a role on the level, else on the nearest level below, else anywhere. */
function findNear(app: App, level: Level, test: (o: PlacedObject) => boolean): PlacedObject | null {
  const levels = app.store.data.levels;
  const i = levels.findIndex((l) => l.id === level.id);
  const order = [level, ...levels.slice(0, Math.max(0, i)).reverse(), ...levels.slice(i + 1)];
  for (const l of order) {
    const hit = app.store.objectsOn(l.id).find(test);
    if (hit) return hit;
  }
  return null;
}

/** Plumbing fixtures (Plumbing/*, Appliances/*, own fixtures) on a level that need water or a drain. */
export function fixturesOn(app: App, levelId: string): Fixture[] {
  const out: Fixture[] = [];
  for (const o of app.store.objectsOn(levelId)) {
    const prof = profileOf(o);
    if (!prof || (!prof.hot && !prof.cold && !prof.drain)) continue;
    out.push({ o, prof, name: o.label || catalog.get(o.catalogId)?.name || 'Fixture' });
  }
  return out;
}

const isRole = (role: string) => (o: PlacedObject): boolean => MEP_ITEMS.get(o.catalogId)?.role === role;

/** Height above `level`'s floor of a point at `h` above `other` level's floor. */
function relHeight(app: App, level: Level, other: string, h: number): number {
  return app.store.elevation(other) + h - level.elevation;
}

/** Compute the runs Connect Fixtures would add (pure apart from reading the plan). */
export function planConnections(app: App, level: Level, opts: ConnectOptions): { runs: MepRun[]; notes: string[] } {
  const fixtures = fixturesOn(app, level.id);
  const runs: MepRun[] = [];
  const notes: string[] = [];
  const add = (kind: RunKind, pts: Vec2[], extra: Partial<MepRun>): void => {
    if (pts.length < 2) return;
    runs.push(makeRun(newId('run'), level.id, kind, pts, { auto: true, ...extra }));
  };
  const route = opts.route;

  if (opts.supply) {
    const heater = findNear(app, level, isRole('water-heater'));
    const shutoff = findNear(app, level, (o) => o.catalogId === 'mep-main-shutoff');
    const hotTargets = fixtures.filter((f) => f.prof.hot);
    const coldTargets = fixtures.filter((f) => f.prof.cold);
    if (!heater && hotTargets.length) notes.push('No water heater found: hot water was not routed.');
    if (heater) {
      const local = frame({ x: heater.x, y: heater.y }, heater.rotation, !!heater.mirrored);
      const r = Math.min(heater.width, heater.depth) / 2;
      const top = relHeight(app, level, heater.levelId, heater.elevation + heater.height * 0.9);
      const hotOut = local({ x: r * 0.62, y: -r * 0.2 });
      const coldIn = local({ x: -r * 0.62, y: -r * 0.2 });
      if (hotTargets.length) {
        const ports = hotTargets.map((f) => fixturePorts(f.o, f.prof).hot!);
        const comb = combRoute(hotOut, ports, { shift: -3 });
        comb.mains.forEach((pts, i) => add('hot', pts, { size: 0.75, elevation: route, ...(i === 0 && sameXY(pts[0], hotOut) ? { riseStart: top } : {}) }));
        comb.branches.forEach((b) => add('hot', b.pts, { size: hotTargets[b.target].prof.supplySize, elevation: route, riseEnd: hotTargets[b.target].prof.supplyHeight }));
      }
      // Cold feeds the heater too when it comes from the main shut-off.
      const coldPorts = coldTargets.map((f) => ({ p: fixturePorts(f.o, f.prof).cold!, rise: f.prof.supplyHeight, size: f.prof.supplySize }));
      if (shutoff) coldPorts.push({ p: coldIn, rise: top, size: 0.75 });
      const source = shutoff ? { x: shutoff.x, y: shutoff.y } : coldIn;
      const sourceRise = shutoff ? relHeight(app, level, shutoff.levelId, shutoff.elevation + shutoff.height / 2) : top;
      if (coldPorts.length) {
        const comb = combRoute(source, coldPorts.map((c) => c.p), { shift: 3 });
        comb.mains.forEach((pts, i) => add('cold', pts, { size: 0.75, elevation: route, ...(i === 0 && sameXY(pts[0], source) ? { riseStart: sourceRise } : {}) }));
        comb.branches.forEach((b) => add('cold', b.pts, { size: coldPorts[b.target].size, elevation: route, riseEnd: coldPorts[b.target].rise }));
      }
    } else if (shutoff && coldTargets.length) {
      const ports = coldTargets.map((f) => fixturePorts(f.o, f.prof).cold!);
      const source = { x: shutoff.x, y: shutoff.y };
      const comb = combRoute(source, ports, { shift: 3 });
      const rise = relHeight(app, level, shutoff.levelId, shutoff.elevation + shutoff.height / 2);
      comb.mains.forEach((pts, i) => add('cold', pts, { size: 0.75, elevation: route, ...(i === 0 && sameXY(pts[0], source) ? { riseStart: rise } : {}) }));
      comb.branches.forEach((b) => add('cold', b.pts, { size: coldTargets[b.target].prof.supplySize, elevation: route, riseEnd: coldTargets[b.target].prof.supplyHeight }));
    } else if (coldTargets.length) notes.push('No water heater or main shut-off found: supply was not routed.');
  }

  if (opts.drains) {
    const drained = fixtures.filter((f) => f.prof.drain);
    if (drained.length) {
      const stackFix = drained.find((f) => f.o.id === opts.stack) ?? autoStack(drained);
      // The stack stands in the wall behind its fixture.
      const sl = frame({ x: stackFix.o.x, y: stackFix.o.y }, stackFix.o.rotation, !!stackFix.o.mirrored);
      const stack = roundP(sl({ x: 0, y: -stackFix.o.depth / 2 - 3 }));
      const ports = drained.map((f) => fixturePorts(f.o, f.prof).drain!);
      const comb = combRoute(stack, ports, { shift: -9 });
      const mainSize = Math.max(2, ...drained.map((f) => f.prof.drainSize));
      // Drains always run in the floor framing, falling toward the stack.
      comb.mains.forEach((pts, i) =>
        add('drain', [...pts].reverse(), { size: mainSize, elevation: 'joists', slope: 0.25, ...(i === 0 && sameXY(pts[0], stack) ? { riseEnd: -(level.floorThickness + 12) } : {}) }),
      );
      comb.branches.forEach((b) => {
        const f = drained[b.target];
        add('drain', [...b.pts].reverse(), { size: f.prof.drainSize, elevation: 'joists', slope: 0.25, riseStart: f.prof.drainHeight });
      });
    }
  }
  return { runs, notes };
}

function sameXY(a: Vec2, b: Vec2): boolean {
  return Math.hypot(a.x - b.x, a.y - b.y) < 0.5;
}

function roundP(p: Vec2): Vec2 {
  return { x: Math.round(p.x * 4) / 4, y: Math.round(p.y * 4) / 4 };
}

/** The stack goes behind the fixture with the biggest drain (a toilet), nearest the middle of the group. */
function autoStack(fs: Fixture[]): Fixture {
  const cx = fs.reduce((s, f) => s + f.o.x, 0) / fs.length;
  const cy = fs.reduce((s, f) => s + f.o.y, 0) / fs.length;
  return [...fs].sort((a, b) => b.prof.drainSize - a.prof.drainSize || Math.hypot(a.o.x - cx, a.o.y - cy) - Math.hypot(b.o.x - cx, b.o.y - cy))[0];
}

const connectOpts: ConnectOptions = { supply: true, drains: true, stack: 'auto', route: 'joists', replace: true };

export async function connectFixtures(app: App): Promise<void> {
  const level = app.level();
  const fixtures = fixturesOn(app, level.id);
  if (!fixtures.length) {
    await app.ui.dialog({
      title: 'Connect Fixtures',
      body: `There are no plumbing fixtures on ${level.name}.\n\nPlace sinks, toilets, tubs, showers, a washer box or appliances from the Library (Plumbing, Appliances, Mechanical > Plumbing), and a water heater, then run Connect Fixtures again.`,
    });
    return;
  }
  const opts = connectOpts;
  if (!fixtures.some((f) => f.o.id === opts.stack)) opts.stack = 'auto';
  const counts = new Map<string, number>();
  for (const f of fixtures) counts.set(f.name, (counts.get(f.name) ?? 0) + 1);
  const summary = [...counts].map(([n, c]) => (c > 1 ? `${c} × ${n}` : n)).join(', ');
  const heater = findNear(app, level, isRole('water-heater'));
  const drained = fixtures.filter((f) => f.prof.drain);
  const fields: Field[] = [
    { kind: 'info', label: 'Fixtures', value: summary },
    { kind: 'info', label: 'Water heater', value: heater ? `${catalog.get(heater.catalogId)?.name ?? 'Water heater'} (${app.store.level(heater.levelId)?.name ?? ''})` : 'None — place one from Mechanical > Plumbing' },
    { kind: 'checkbox', label: 'Hot & cold supply', value: opts.supply, set: (v) => (opts.supply = v) },
    {
      kind: 'select',
      label: 'Supply runs',
      value: opts.route,
      options: [
        { value: 'joists', label: 'In floor joists' },
        { value: 'ceiling', label: 'In ceiling below the next floor' },
      ],
      set: (v) => (opts.route = v as RunElevation),
    },
    { kind: 'checkbox', label: 'Drains to main stack', value: opts.drains, set: (v) => (opts.drains = v) },
    {
      kind: 'select',
      label: 'Stack behind',
      value: opts.stack,
      options: [{ value: 'auto', label: 'Automatic (largest drain)' }, ...drained.map((f, i) => ({ value: f.o.id, label: `${f.name} #${i + 1} (${formatLength(f.o.x)}, ${formatLength(f.o.y)})` }))],
      set: (v) => (opts.stack = v),
    },
    { kind: 'checkbox', label: 'Replace earlier auto-routed pipes on this floor', value: opts.replace, set: (v) => (opts.replace = v) },
  ];
  const r = await app.ui.dialog({
    title: `Connect Fixtures — ${level.name}`,
    width: '480px',
    sections: [{ title: 'Routing', fields }],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Connect', primary: true },
    ],
  });
  if (r !== 'ok') return;
  if (!opts.supply && !opts.drains) return;
  const { runs, notes } = planConnections(app, level, opts);
  if (!runs.length) {
    app.ui.toast(notes[0] ?? 'Nothing to connect.', 'error');
    return;
  }
  app.store.commit((d) => {
    const list = ensureRuns(d);
    if (opts.replace) d.mepRuns = list.filter((x) => !(x.auto && x.levelId === level.id));
    ensureRuns(d).push(...runs);
  });
  const lf = (k: RunKind): number => runs.filter((x) => x.kind === k).reduce((s, x) => s + planLength(x.pts), 0);
  const parts = (['hot', 'cold', 'drain'] as RunKind[]).filter((k) => lf(k) > 0).map((k) => `${formatLength(lf(k))} ${k === 'drain' ? 'drain' : `${k} water`}`);
  app.ui.toast(`Connected ${fixtures.length} fixture${fixtures.length === 1 ? '' : 's'}: ${parts.join(', ')}.${notes.length ? ` ${notes.join(' ')}` : ''}`, notes.length ? 'info' : 'success');
}

/** Auto-routed runs on a level. */
export function autoRunsOn(app: App, levelId: string): MepRun[] {
  return allRuns(app).filter((r) => r.auto && r.levelId === levelId);
}
