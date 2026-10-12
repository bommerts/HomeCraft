// The light sources of a fixture, as Chief's LIGHT DATA panel edits them
// [M p.701-703]: each source is a Point or Spot light with a Max Intensity
// in lumens, a colour (temperature in Kelvin or a custom colour), spot Tilt /
// Direction / Cut Off angles and Drop Off Rate, an Offset from the mounting
// surface (From Base, X, Y), On, Casts Shadows and Show Position.
//
// A fixture's sources come from its library item (LightSpecs) until the
// first edit, which stores the whole list in props.lightSources. Fixture
// level settings: props.on (all its lights), props.brightness (Adjust
// Brightness, %), and, for unedited fixtures, props.lumens (total output)
// and props.kelvin. Light Sets (plan.lightSets) override On and Brightness
// while one is in use.
//
// Pure data (no DOM, no three.js) so it can be unit-tested.

import type { PlacedObject, PlanData } from '../../core/model';
import type { CatalogItem, LightSpec } from '../../core/registry';
import { electricalSettings, type LightSet } from './types';

export interface SourceData {
  name: string;
  type: 'point' | 'spot';
  lumens: number;
  /** Colour temperature; null when `color` is a custom colour. */
  kelvin: number | null;
  color?: string;
  /** Degrees: -90 straight down, 0 level, 90 straight up. */
  tilt: number;
  /** Degrees in plan: 0 to the right, counter-clockwise on screen. */
  direction: number;
  /** Full cone angle in degrees (180 = a half sphere). */
  cutoff: number;
  /** 0 = sharp edge, 1 = soft (the cone's edge fades out). */
  dropoff: number;
  /** Distance from the surface the fixture is mounted on (ceiling, wall or floor). */
  fromBase: number;
  /** Offsets from the fixture's centre along the mounting surface. */
  x: number;
  y: number;
  on: boolean;
  shadows: boolean;
  showPosition: boolean;
}

const num = (v: unknown, d: number, lo = -Infinity, hi = Infinity): number => {
  const n = Number(v);
  return Number.isFinite(n) && v !== null && v !== '' ? Math.max(lo, Math.min(hi, n)) : d;
};

const deg = (r: number): number => (r * 180) / Math.PI;
const rad = (d: number): number => (d * Math.PI) / 180;

type Mount = 'wall' | 'ceiling' | 'floor';
const mountOf = (item: CatalogItem | undefined): Mount => (item?.mount === 'wall' ? 'wall' : item?.mount === 'ceiling' ? 'ceiling' : 'floor');

/** A local (object space, y up, z front) vector turned into plan/world axes (x, up, plan y). */
function toWorldDir(o: Pick<PlacedObject, 'rotation' | 'mirrored'>, v: [number, number, number]): [number, number, number] {
  const x = o.mirrored ? -v[0] : v[0];
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return [x * c - v[2] * s, v[1], x * s + v[2] * c];
}

/** Local position of a source from its offsets (the inverse of specToSource). */
export function sourceLocal(o: Pick<PlacedObject, 'width' | 'depth' | 'height'>, mount: Mount, src: Pick<SourceData, 'fromBase' | 'x' | 'y'>): [number, number, number] {
  if (mount === 'ceiling') return [src.x, o.height - src.fromBase, src.y];
  if (mount === 'wall') return [src.x, o.height / 2 + src.y, -o.depth / 2 + src.fromBase];
  return [src.x, src.fromBase, src.y];
}

/** World direction (x, up, plan y) of a spot from its tilt and direction. */
export function sourceDir(src: Pick<SourceData, 'tilt' | 'direction'>): [number, number, number] {
  const t = rad(src.tilt);
  const a = rad(src.direction);
  return [Math.cos(t) * Math.cos(a), Math.sin(t), -Math.cos(t) * Math.sin(a)];
}

/** A library LightSpec as editable source data. */
export function specToSource(o: PlacedObject, item: CatalogItem | undefined, spec: LightSpec, i: number, lumens: number, kelvin: number | null): SourceData {
  const mount = mountOf(item);
  const [px, py, pz] = spec.position;
  let fromBase: number;
  let x: number;
  let y: number;
  if (mount === 'ceiling') [fromBase, x, y] = [o.height - py, px, pz];
  else if (mount === 'wall') [fromBase, x, y] = [pz + o.depth / 2, px, py - o.height / 2];
  else [fromBase, x, y] = [py, px, pz];
  let tilt = -90;
  let direction = 0;
  const spot = spec.type !== 'point';
  if (spot) {
    const t = spec.target ?? [px, py - 100, pz];
    const [dx, dy, dz] = toWorldDir(o, [t[0] - px, t[1] - py, t[2] - pz]);
    const h = Math.hypot(dx, dz);
    tilt = Math.round(deg(Math.atan2(dy, h)) * 10) / 10;
    direction = h < 1e-6 ? 0 : Math.round(((deg(Math.atan2(-dz, dx)) + 360) % 360) * 10) / 10;
  }
  const half = spec.type === 'rect' ? 80 : spec.angle ?? 45;
  const r = (v: number): number => Math.round(v * 100) / 100;
  return {
    name: `Light ${i + 1}`,
    type: spot ? 'spot' : 'point',
    lumens: Math.round(lumens),
    kelvin: spec.color && kelvin === null ? null : kelvin ?? 2700,
    color: spec.color,
    tilt,
    direction,
    cutoff: Math.min(180, Math.round(half * 2)),
    dropoff: 0.65,
    fromBase: r(fromBase),
    x: r(x),
    y: r(y),
    on: true,
    shadows: false,
    showPosition: false,
  };
}

/** Clean up a stored source. */
export function sanitizeSource(v: unknown, i: number): SourceData | null {
  if (!v || typeof v !== 'object') return null;
  const s = v as Partial<SourceData>;
  const k = s.kelvin === null ? null : num(s.kelvin, 2700, 1000, 12000);
  return {
    name: typeof s.name === 'string' && s.name ? s.name : `Light ${i + 1}`,
    type: s.type === 'spot' ? 'spot' : 'point',
    lumens: num(s.lumens, 800, 0, 100000),
    kelvin: k === null && !/^#[0-9a-f]{6}$/i.test(String(s.color ?? '')) ? 2700 : k,
    color: typeof s.color === 'string' && /^#[0-9a-f]{6}$/i.test(s.color) ? s.color : undefined,
    tilt: num(s.tilt, -90, -90, 90),
    direction: ((num(s.direction, 0) % 360) + 360) % 360,
    cutoff: num(s.cutoff, 90, 1, 180),
    dropoff: num(s.dropoff, 0.65, 0, 1),
    fromBase: num(s.fromBase, 0, -240, 240),
    x: num(s.x, 0, -240, 240),
    y: num(s.y, 0, -240, 240),
    on: s.on !== false,
    shadows: !!s.shadows,
    showPosition: !!s.showPosition,
  };
}

/** Has the fixture's source list been edited (stored on the object)? */
export function hasOwnSources(o: PlacedObject): boolean {
  return Array.isArray(o.props?.lightSources) && (o.props!.lightSources as unknown[]).length > 0;
}

/** The fixture's light sources (stored ones, else its library item's, scaled to props.lumens). */
export function fixtureSources(o: PlacedObject, item: CatalogItem | undefined): SourceData[] {
  if (hasOwnSources(o)) {
    return (o.props!.lightSources as unknown[]).map((v, i) => sanitizeSource(v, i)).filter((s): s is SourceData => !!s);
  }
  if (!item?.lights) return [];
  let specs: LightSpec[] = [];
  try {
    specs = item.lights(o);
  } catch {
    return [];
  }
  const total = specs.reduce((s, l) => s + Math.max(0, l.lumens), 0);
  const want = Number(o.props?.lumens);
  const scale = Number.isFinite(want) && want >= 0 && total > 0 ? want / total : 1;
  const k = Number(o.props?.kelvin);
  const kelvin = Number.isFinite(k) && k >= 1000 ? k : null;
  return specs.map((spec, i) => {
    const src = specToSource(o, item, spec, i, Math.max(0, spec.lumens) * scale, kelvin ?? (spec.color ? null : 2700));
    if (kelvin !== null) src.color = undefined;
    return src;
  });
}

/** Total output of a fixture in lumens (all its sources). */
export function fixtureLumens(o: PlacedObject, item: CatalogItem | undefined): number {
  return fixtureSources(o, item).reduce((s, x) => s + x.lumens, 0);
}

/** The fixture's colour temperature (its first source's), or null for a custom colour. */
export function fixtureKelvin(o: PlacedObject, item: CatalogItem | undefined): number | null {
  const first = fixtureSources(o, item)[0];
  return first ? first.kelvin : 2700;
}

/** Store an edited source list on the object. */
export function storeSources(o: PlacedObject, list: SourceData[]): void {
  o.props = { ...(o.props ?? {}), lightSources: list.map((s) => ({ ...s })) };
  if (o.props.lumens !== undefined) delete o.props.lumens;
  if (o.props.kelvin !== undefined) delete o.props.kelvin;
}

/** Set a fixture's total output (scaling each of its sources). */
export function setFixtureLumens(o: PlacedObject, item: CatalogItem | undefined, total: number): void {
  if (!hasOwnSources(o)) {
    o.props = { ...(o.props ?? {}), lumens: Math.max(0, total) };
    return;
  }
  const list = fixtureSources(o, item);
  const cur = list.reduce((s, x) => s + x.lumens, 0);
  for (const s of list) s.lumens = Math.round(cur > 0 ? (s.lumens * total) / cur : total / list.length);
  storeSources(o, list);
}

/** Set every source of a fixture to a colour temperature. */
export function setFixtureKelvin(o: PlacedObject, item: CatalogItem | undefined, kelvin: number): void {
  if (!hasOwnSources(o)) {
    o.props = { ...(o.props ?? {}), kelvin };
    return;
  }
  const list = fixtureSources(o, item);
  for (const s of list) {
    s.kelvin = kelvin;
    s.color = undefined;
  }
  storeSources(o, list);
}

// ---------------------------------------------------------------------------
// On / brightness, by light set

/** The Light Set in use in 3D views (null: the Default Light Set, i.e. each fixture's own On). */
export function activeLightSet(d: PlanData): LightSet | null {
  const id = electricalSettings(d.settings).lightSet;
  return (id && d.lightSets?.find((s) => s.id === id)) || null;
}

/** Is a fixture on, and at what brightness (0..1), in the light set in use? */
export function lightState(d: PlanData, o: PlacedObject, set: LightSet | null = activeLightSet(d)): { on: boolean; brightness: number } {
  if (set) return { on: !!set.on[o.id], brightness: num(set.brightness?.[o.id], 100, 0, 1000) / 100 };
  return { on: o.props?.on !== false, brightness: num(o.props?.brightness, 100, 0, 1000) / 100 };
}

/** Turn fixtures on or off in the light set in use (or their own On in the Default Light Set). */
export function setLightsOn(d: PlanData, ids: Iterable<string>, on: boolean): void {
  const set = activeLightSet(d);
  for (const id of ids) {
    if (set) {
      set.on = { ...set.on, [id]: on };
      continue;
    }
    const o = d.objects.find((x) => x.id === id);
    if (o) o.props = { ...(o.props ?? {}), on };
  }
}

/** Set fixtures' brightness (percent) in the light set in use (or their own). */
export function setBrightness(d: PlanData, ids: Iterable<string>, percent: number): void {
  const set = activeLightSet(d);
  const p = Math.max(0, Math.min(1000, Math.round(percent)));
  for (const id of ids) {
    if (set) {
      set.brightness = { ...(set.brightness ?? {}), [id]: p };
      continue;
    }
    const o = d.objects.find((x) => x.id === id);
    if (o) o.props = { ...(o.props ?? {}), brightness: p };
  }
}
