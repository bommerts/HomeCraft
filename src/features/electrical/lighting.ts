// Interior lighting in 3D. The 'interior-lights' builder (order 55) turns
// the LightSpecs of EVERY library object (these fixtures and any lamp from
// another feature) into light sources with physically sensible intensity
// (lumens -> candela, scaled for a scene modelled in inches, decay 2) and a
// Kelvin colour. Only a capped pool of real three.js lights exists (default
// 12, no shadows); every frame the pool is handed to the sources that matter
// most to the camera on the visible levels. The pool size only changes on a
// rebuild, so the shaders are not recompiled while you move around.
//
// 3D > Interior Lights toggles them; they come on by themselves in the
// walk-through and when the sun is down.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { BuildContext, BuiltLight } from '../../core/build3d';
import { catalog, registerBuilder3D, registerCommand, registerPrefsSection, type LightSpec } from '../../core/registry';
import type { PlacedObject } from '../../core/model';
import { lightColor, lightRange, lumensToCandela, poolSizes, sceneIntensity, topN } from './photometry';

// ---------------------------------------------------------------------------
// Preferences

export interface LightingPrefs {
  /** Multiplier on every fixture's output. */
  brightness: number;
  /** Most real-time lights at once. */
  maxLights: number;
  /** Turn interior lights on in walk-through and at night. */
  autoOn: boolean;
}

const PREF_KEY = 'electrical.lighting';
const DEFAULT_PREFS: LightingPrefs = { brightness: 1, maxLights: 12, autoOn: true };

export function lightingPrefs(app: App): LightingPrefs {
  const raw = (app.prefs.get(PREF_KEY) ?? {}) as Partial<LightingPrefs>;
  const n = (v: unknown, d: number, lo: number, hi: number): number => (Number.isFinite(Number(v)) ? Math.max(lo, Math.min(hi, Number(v))) : d);
  return {
    brightness: n(raw.brightness, DEFAULT_PREFS.brightness, 0, 10),
    maxLights: Math.round(n(raw.maxLights, DEFAULT_PREFS.maxLights, 0, 32)),
    autoOn: raw.autoOn === undefined ? DEFAULT_PREFS.autoOn : !!raw.autoOn,
  };
}

function setLightingPref(app: App, patch: Partial<LightingPrefs>): void {
  app.prefs.set(PREF_KEY, { ...lightingPrefs(app), ...patch });
}

registerPrefsSection({
  id: 'interior-lighting',
  title: 'Interior Lighting (3D)',
  order: 40,
  fields: (app) => {
    const p = lightingPrefs(app);
    return [
      { kind: 'number', label: 'Brightness', value: Math.round(p.brightness * 100), min: 0, max: 1000, step: 10, unit: '%', set: (v) => setLightingPref(app, { brightness: v / 100 }) },
      {
        kind: 'number',
        label: 'Most lights at once',
        value: p.maxLights,
        min: 0,
        max: 32,
        step: 1,
        set: (v) => {
          setLightingPref(app, { maxLights: v });
          app.view3d.requestRebuild();
        },
      },
      { kind: 'checkbox', label: 'Turn on in walk-through and at night', value: p.autoOn, set: (v) => setLightingPref(app, { autoOn: v }) },
    ];
  },
});

// ---------------------------------------------------------------------------
// Sources

export interface LightSource {
  objectId: string;
  levelId: string;
  layer: string;
  type: 'point' | 'spot';
  pos: THREE.Vector3;
  target: THREE.Vector3 | null;
  color: THREE.Color;
  /** Luminous intensity in candela (in the beam for spots). */
  candela: number;
  /** Spot half-angle in radians. */
  angle: number;
  /** Cut-off distance in inches. */
  range: number;
}

interface Pool {
  kind: 'point' | 'spot';
  sources: LightSource[];
}

/** Pool lights of the current builds -> their sources. */
const pools = new WeakMap<THREE.Light, Pool>();

/** Kelvin of a light spec / object: the object's property, the spec's colour, else 2700 K. */
function colorFor(o: PlacedObject, spec: LightSpec): THREE.Color {
  const k = Number(o.props?.kelvin);
  if (Number.isFinite(k) && k >= 1000) {
    const [r, g, b] = lightColor(k);
    return new THREE.Color(r, g, b);
  }
  if (spec.color) return new THREE.Color(spec.color);
  const [r, g, b] = lightColor(2700);
  return new THREE.Color(r, g, b);
}

/** World transform of a placed object (as the core objects builder places it). */
function objectMatrix(ctx: BuildContext, o: PlacedObject): THREE.Matrix4 {
  const g = new THREE.Object3D();
  g.position.set(o.x, ctx.elevation(o.levelId) + o.elevation, o.y);
  g.rotation.y = -o.rotation;
  if (o.mirrored) g.scale.x = -1;
  g.updateMatrixWorld(true);
  return g.matrixWorld;
}

/** The diagonal of the room an object stands in, for its light's reach. */
function roomDiagonal(ctx: BuildContext, o: PlacedObject): number | null {
  const room = ctx.store.roomAt(o.levelId, { x: o.x, y: o.y });
  if (!room) return null;
  const xs = room.inner.map((p) => p.x);
  const ys = room.inner.map((p) => p.y);
  return Math.hypot(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys));
}

/** Every light source in the plan: lit fixtures' LightSpecs in world space. */
export function collectSources(ctx: BuildContext): LightSource[] {
  const out: LightSource[] = [];
  for (const o of ctx.plan.objects) {
    const item = catalog.get(o.catalogId);
    if (!item?.lights || o.props?.on === false) continue;
    let specs: LightSpec[];
    try {
      specs = item.lights(o);
    } catch (err) {
      console.error(`Lights of ${o.catalogId} failed`, err);
      continue;
    }
    if (!specs.length) continue;
    // A lumens property scales the item's own outputs to that total.
    const total = specs.reduce((s, l) => s + Math.max(0, l.lumens), 0);
    const want = Number(o.props?.lumens);
    const scale = Number.isFinite(want) && want >= 0 && total > 0 ? want / total : 1;
    const m = objectMatrix(ctx, o);
    const reach = lightRange(roomDiagonal(ctx, o));
    for (const spec of specs) {
      const lumens = Math.max(0, spec.lumens) * scale;
      if (lumens <= 0) continue;
      const type = spec.type === 'point' ? 'point' : 'spot';
      const half = spec.type === 'rect' ? 80 : spec.angle ?? 45;
      const pos = new THREE.Vector3(...spec.position).applyMatrix4(m);
      const target =
        type === 'spot' ? new THREE.Vector3(...(spec.target ?? [spec.position[0], spec.position[1] - 100, spec.position[2]])).applyMatrix4(m) : null;
      out.push({
        objectId: o.id,
        levelId: o.levelId,
        layer: item.layer ?? 'objects',
        type,
        pos,
        target,
        color: colorFor(o, spec),
        candela: lumensToCandela(lumens, type, half),
        angle: (Math.min(88, half) * Math.PI) / 180,
        range: reach,
      });
    }
  }
  return out;
}

/** Lights the core objects builder already made from LightSpecs: this feature replaces them. */
function removeCoreFixtureLights(ctx: BuildContext): void {
  const list = (ctx as unknown as { lights?: BuiltLight[] }).lights;
  if (!Array.isArray(list)) return;
  for (let i = list.length - 1; i >= 0; i--) {
    const { light, meta } = list[i];
    if (pools.has(light) || meta.ref?.type !== 'object') continue;
    const o = ctx.store.object(meta.ref.id);
    if (!o || !catalog.get(o.catalogId)?.lights) continue;
    light.removeFromParent();
    const spot = light as THREE.SpotLight;
    if (spot.isSpotLight) spot.target.removeFromParent();
    list.splice(i, 1);
  }
}

registerBuilder3D({
  id: 'interior-lights',
  order: 55,
  build(c) {
    const ctx = c as BuildContext;
    removeCoreFixtureLights(ctx);
    const sources = collectSources(ctx);
    if (!sources.length) return;
    const prefs = lightingPrefs(ctx.app);
    const nPoint = sources.filter((s) => s.type === 'point').length;
    const sizes = poolSizes(nPoint, sources.length - nPoint, prefs.maxLights);
    const made: THREE.Light[] = [];
    for (let i = 0; i < sizes.point; i++) {
      const l = new THREE.PointLight(0xffffff, 0, 300, 2);
      l.castShadow = false;
      l.name = 'interior-light';
      pools.set(l, { kind: 'point', sources });
      ctx.addLight(l, { kind: 'interior' });
      made.push(l);
    }
    for (let i = 0; i < sizes.spot; i++) {
      const l = new THREE.SpotLight(0xffffff, 0, 300, Math.PI / 4, 0.65, 2);
      l.castShadow = false;
      l.name = 'interior-light';
      pools.set(l, { kind: 'spot', sources });
      ctx.addLight(l, { kind: 'interior' });
      made.push(l);
    }
    try {
      assign(ctx.app, made);
    } catch {
      // No camera yet (e.g. an export build before the view exists).
    }
  },
});

// ---------------------------------------------------------------------------
// Assigning the pool every frame

/** How much a source matters to the current view (0 = not shown). */
function scorer(app: App): (s: LightSource) => number {
  const v = app.view3d;
  const cam = v.camera.position;
  const walking = v.mode === 'walk';
  const levels = app.store.data.levels;
  const cur = app.levelId;
  const curIdx = levels.findIndex((l) => l.id === cur);
  const levelIdx = new Map(levels.map((l, i) => [l.id, i]));
  const layerOn = new Map<string, boolean>();
  return (s) => {
    let on = layerOn.get(s.layer);
    if (on === undefined) layerOn.set(s.layer, (on = app.isLayerVisible3d(s.layer)));
    if (!on) return 0;
    const li = levelIdx.get(s.levelId) ?? 0;
    if (walking && s.levelId !== cur) return 0;
    if (!walking && !v.showLevelsAbove && li > curIdx) return 0;
    const d2 = Math.max(cam.distanceToSquared(s.pos), 144);
    let score = (s.candela * (s.type === 'spot' ? 0.6 : 1)) / d2;
    if (s.levelId !== cur) score *= 0.2;
    return score;
  };
}

function assign(app: App, lights: THREE.Light[]): void {
  if (!lights.length) return;
  const brightness = lightingPrefs(app).brightness;
  const score = scorer(app);
  for (const kind of ['point', 'spot'] as const) {
    const pool = lights.filter((l) => pools.get(l)?.kind === kind);
    if (!pool.length) continue;
    const sources = pools.get(pool[0])!.sources.filter((s) => s.type === kind);
    const chosen = topN(sources, pool.length, score);
    pool.forEach((l, i) => {
      const s = chosen[i];
      if (!s) {
        l.intensity = 0;
        return;
      }
      l.position.copy(s.pos);
      l.color.copy(s.color);
      l.intensity = sceneIntensity(s.candela, brightness);
      const pl = l as THREE.PointLight | THREE.SpotLight;
      pl.distance = s.range;
      pl.decay = 2;
      if (kind === 'spot' && s.target) {
        const sp = l as THREE.SpotLight;
        sp.angle = s.angle;
        sp.penumbra = 0.65;
        sp.target.position.copy(s.target);
        sp.target.updateMatrixWorld();
      }
    });
  }
}

// ---------------------------------------------------------------------------
// On / off: manual toggle, automatic in walk-through and at night

const state = { manual: null as boolean | null, lastAuto: null as boolean | null, applied: null as boolean | null };

/** Is the sun below the horizon (or switched off by a sun/time-of-day feature)? */
export function sunIsDown(app: App): boolean {
  const sun = app.view3d.sun;
  if (!sun.visible || sun.intensity < 0.15) return true;
  return sun.position.y - sun.target.position.y < 0;
}

function autoWanted(app: App): boolean {
  if (!lightingPrefs(app).autoOn) return false;
  return app.view3d.mode === 'walk' || sunIsDown(app);
}

/** Keep view3d.interiorLights in line with the toggle and the automatic rule. */
export function syncInteriorLights(app: App): void {
  const v = app.view3d;
  // Someone else (a light-set or rendering feature) switched them: respect it.
  if (state.applied !== null && v.interiorLights !== state.applied) state.manual = v.interiorLights;
  const auto = autoWanted(app);
  if (auto !== state.lastAuto) {
    state.lastAuto = auto;
    state.manual = null;
  }
  const want = state.manual ?? auto;
  if (v.interiorLights !== want) v.interiorLights = want;
  state.applied = want;
}

export function toggleInteriorLights(app: App): void {
  state.manual = !app.view3d.interiorLights;
  syncInteriorLights(app);
}

registerCommand({
  id: 'electrical.interiorLights',
  label: 'Interior Lights',
  menu: '3D',
  order: 40,
  checked: (app) => app.view3d.interiorLights,
  run: (app) => toggleInteriorLights(app),
});

/** Frame hook: switch on/off automatically and hand the pool to the sources nearest the camera. */
export function lightingFrame(app: App): void {
  syncInteriorLights(app);
  if (!app.view3d.interiorLights) return;
  const lights = app.view3d.lights.map((b) => b.light).filter((l) => pools.has(l));
  assign(app, lights);
}
