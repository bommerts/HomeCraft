// Interior lighting in 3D. The 'interior-lights' builder (order 55) turns
// the light sources of EVERY library object (these fixtures and any lamp from
// another feature: their LightSpecs, or the sources edited on the LIGHT DATA
// panel, see lightsources.ts) into lights with physically sensible intensity
// (lumens -> candela, scaled for a scene modelled in inches, decay 2) and a
// Kelvin colour. Only a capped pool of real three.js lights exists (default
// 12, no shadows; sources set to Casts Shadows get a small pool of their
// own); every frame the pool is handed to the sources that matter most to
// the camera on the visible levels (in a Light Set, only the set's lights).
// The pool sizes only change on a rebuild, so the shaders are not
// recompiled while you move around. Sources with Show Position get a small
// crosshair at the light.
//
// 3D > Interior Lights toggles them; they come on by themselves in the
// walk-through and when the sun is down.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { BuildContext, BuiltLight } from '../../core/build3d';
import { catalog, registerBuilder3D, registerCommand, registerPrefsSection } from '../../core/registry';
import type { PlacedObject } from '../../core/model';
import { activeLightSet, fixtureSources, lightState, sourceDir, sourceLocal, type SourceData } from './lightsources';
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
  /** Spot cone softness (three.js penumbra). */
  penumbra: number;
  shadows: boolean;
  showPosition: boolean;
}

interface Pool {
  kind: 'point' | 'spot';
  shadows: boolean;
  sources: LightSource[];
}

/** Most shadow-casting interior lights at once (each renders a shadow map). */
const MAX_SHADOW_SPOTS = 4;
const MAX_SHADOW_POINTS = 1;

/** Pool lights of the current builds -> their sources. */
const pools = new WeakMap<THREE.Light, Pool>();

/** A source's colour: its temperature, else its custom colour, else 2700 K. */
function colorFor(src: SourceData): THREE.Color {
  if (src.kelvin === null && src.color) return new THREE.Color(src.color);
  const [r, g, b] = lightColor(src.kelvin ?? 2700);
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

/** Every light source in the plan that is on (in the light set in use), in world space. */
export function collectSources(ctx: BuildContext): LightSource[] {
  const out: LightSource[] = [];
  const set = activeLightSet(ctx.plan);
  for (const o of ctx.plan.objects) {
    const item = catalog.get(o.catalogId);
    if (!item?.lights) continue;
    const state = lightState(ctx.plan, o, set);
    if (!state.on || state.brightness <= 0) continue;
    let sources: SourceData[];
    try {
      sources = fixtureSources(o, item);
    } catch (err) {
      console.error(`Lights of ${o.catalogId} failed`, err);
      continue;
    }
    if (!sources.length) continue;
    const m = objectMatrix(ctx, o);
    const reach = lightRange(roomDiagonal(ctx, o));
    const mount = item.mount === 'wall' ? 'wall' : item.mount === 'ceiling' ? 'ceiling' : 'floor';
    for (const src of sources) {
      const lumens = src.lumens * state.brightness;
      if (!src.on || lumens <= 0) continue;
      const pos = new THREE.Vector3(...sourceLocal(o, mount, src)).applyMatrix4(m);
      const spot = src.type === 'spot';
      const half = Math.max(1, Math.min(89, src.cutoff / 2));
      const target = spot ? pos.clone().add(new THREE.Vector3(...sourceDir(src)).multiplyScalar(100)) : null;
      out.push({
        objectId: o.id,
        levelId: o.levelId,
        layer: item.layer ?? 'objects',
        type: spot ? 'spot' : 'point',
        pos,
        target,
        color: colorFor(src),
        candela: lumensToCandela(lumens, spot ? 'spot' : 'point', half),
        angle: (half * Math.PI) / 180,
        range: reach,
        penumbra: Math.max(0, Math.min(1, src.dropoff)),
        shadows: src.shadows,
        showPosition: src.showPosition,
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

let positionMarkMat: THREE.LineBasicMaterial | null = null;

/** Show Position in Camera View: a small crosshair at each such light. */
function addPositionMarks(ctx: BuildContext, sources: LightSource[]): void {
  const marks = sources.filter((s) => s.showPosition);
  if (!marks.length) return;
  const pts: number[] = [];
  const r = 3;
  for (const s of marks) {
    const { x, y, z } = s.pos;
    pts.push(x - r, y, z, x + r, y, z, x, y - r, z, x, y + r, z, x, y, z - r, x, y, z + r);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pts, 3));
  positionMarkMat ??= new THREE.LineBasicMaterial({ color: 0xff8c00, depthTest: false, transparent: true });
  const lines = new THREE.LineSegments(g, positionMarkMat);
  lines.renderOrder = 999;
  lines.name = 'light-positions';
  ctx.add(lines, { layer: 'electrical', shadows: false, keepUVs: true });
}

function makePool(ctx: BuildContext, kind: 'point' | 'spot', shadows: boolean, n: number, sources: LightSource[], made: THREE.Light[]): void {
  for (let i = 0; i < n; i++) {
    const l = kind === 'point' ? new THREE.PointLight(0xffffff, 0, 300, 2) : new THREE.SpotLight(0xffffff, 0, 300, Math.PI / 4, 0.65, 2);
    l.castShadow = shadows;
    if (shadows) {
      l.shadow.mapSize.set(kind === 'point' ? 512 : 1024, kind === 'point' ? 512 : 1024);
      l.shadow.bias = -0.0005;
      (l.shadow.camera as THREE.PerspectiveCamera).near = 2;
      (l.shadow.camera as THREE.PerspectiveCamera).far = 600;
    }
    l.name = 'interior-light';
    pools.set(l, { kind, shadows, sources });
    ctx.addLight(l, { kind: 'interior' });
    made.push(l);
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
    addPositionMarks(ctx, sources);
    const prefs = lightingPrefs(ctx.app);
    // A Light Set uses the lights that are on in it, regardless of distance (up to the GPU's practical limit).
    const cap = activeLightSet(ctx.plan) ? Math.max(prefs.maxLights, Math.min(32, sources.length)) : prefs.maxLights;
    const plain = sources.filter((s) => !s.shadows);
    const nPoint = plain.filter((s) => s.type === 'point').length;
    const sizes = poolSizes(nPoint, plain.length - nPoint, cap);
    const made: THREE.Light[] = [];
    makePool(ctx, 'point', false, sizes.point, sources, made);
    makePool(ctx, 'spot', false, sizes.spot, sources, made);
    const shadowSpots = sources.filter((s) => s.shadows && s.type === 'spot').length;
    const shadowPoints = sources.filter((s) => s.shadows && s.type === 'point').length;
    makePool(ctx, 'spot', true, Math.min(MAX_SHADOW_SPOTS, shadowSpots), sources, made);
    makePool(ctx, 'point', true, Math.min(MAX_SHADOW_POINTS, shadowPoints), sources, made);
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
  for (const [kind, shadows] of [
    ['point', false],
    ['spot', false],
    ['point', true],
    ['spot', true],
  ] as const) {
    const pool = lights.filter((l) => pools.get(l)?.kind === kind && pools.get(l)?.shadows === shadows);
    if (!pool.length) continue;
    const sources = pools.get(pool[0])!.sources.filter((s) => s.type === kind && s.shadows === shadows);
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
        sp.penumbra = s.penumbra;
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
