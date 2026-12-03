// Rendering techniques (Chief Architect's 3D > Rendering Techniques), per view:
//   Standard               the materials as built
//   Vector View            material colours (no textures) with optional shading
//                          contrast and shadows, black surface edge lines
//   Clay                   every surface one matte colour, ambient occlusion,
//                          stronger sun shading, terrain kept
//   Glass House            shell see-through in one tint, objects solid, edge lines
//   Technical Illustration Gooch warm (lit) / cool (unlit) shading blended with
//                          the material colours, edge lines, shadows
//   Watercolor             standard materials + a painterly post-process (postfx.ts)
//   Hand Drawn Lines       paper-white surfaces with sketchy, overshooting strokes
//   Duotone                standard materials + a Light/Dark colour ramp (postfx.ts)
// Physically Based is the path tracer (pathtracer.ts); the rasteriser then
// shows the standard materials.
//
// Techniques swap the materials of the built model's meshes (the originals
// are restored when leaving) and add edge-line overlays. Edges are found per
// layer and floor (edges.ts) and cached by the exact geometry of each group,
// so a rebuild after an edit only recomputes the groups that changed.

import * as THREE from 'three';
import { LineMaterial } from 'three/examples/jsm/lines/LineMaterial.js';
import { LineSegments2 } from 'three/examples/jsm/lines/LineSegments2.js';
import { LineSegmentsGeometry } from 'three/examples/jsm/lines/LineSegmentsGeometry.js';
import type { App } from '../../core/app';
import { getMaterial } from '../../core/materials';
import type { MeshMeta } from '../../core/registry';
import { featureEdges, hashFloats, sketchSegments } from './edges';
import { isGlassy, isHiddenByView, isShown, worldTriangles } from './meshdata';
import type { RenderSettings, TechniqueId } from './settings';
import type { SunController } from './sun';

/** Layers that form the building shell (see-through in Glass House). */
export const SHELL_LAYERS = new Set([
  'walls',
  'floors',
  'ceilings',
  'roof',
  'roofs',
  'foundation',
  'foundations',
  'framing',
  'doors',
  'windows',
  'stairs',
  'railings',
  'decks',
  'porches',
  'columns',
  'beams',
  'structure',
  'soffits',
  'moldings',
  'trim',
  'gutters',
  'fascia',
  'skylights',
  'dormers',
  'chimneys',
  'ceiling-framing',
  'roof-framing',
  'wall-framing',
  'floor-framing',
]);

/** Layers that never get edge lines (smooth or very large surfaces). */
const NO_EDGE_LAYERS = new Set(['terrain', 'ground', 'site-ground', 'water']);

/** Techniques that can carry Hand Drawn Lines on Top (Chief: Standard, PBR, Clay, Watercolor, Duotone). */
const HAND_DRAWN_ON_TOP = new Set<TechniqueId>(['standard', 'clay', 'watercolor', 'duotone']);

export interface TechniqueTraits {
  edges: boolean;
  /** Replace materials (false for Standard, Watercolor and Duotone). */
  swap: boolean;
  shadows: boolean;
  /** Plain background that replaces the sky, or null. */
  background: string | null;
  /** Tone mapping off (flat, non-photoreal techniques show their colours as they are). */
  flat: boolean;
  /** Always uses ambient occlusion. */
  ao: boolean;
  /** Edge lines are hand drawn. */
  sketch: boolean;
  /** Sky fill scale (more contrast in Clay). */
  ambient: number;
  /** Exposure multiplier (Clay's light surfaces would otherwise burn out). */
  exposure: number;
}

export function techniqueTraits(id: TechniqueId): TechniqueTraits {
  const base: TechniqueTraits = { edges: false, swap: false, shadows: true, background: null, flat: false, ao: false, sketch: false, ambient: 1, exposure: 1 };
  switch (id) {
    case 'clay':
      // Soft grey creases (like the shading of a clay model's edges) over strong ambient occlusion.
      return { ...base, edges: true, swap: true, ao: true, ambient: 0.55, exposure: 0.8 };
    case 'glass':
      return { ...base, edges: true, swap: true, shadows: false, background: '#f3f6fa', flat: true };
    case 'technical':
      // An illustration on white (the generated sky, untoned, turned cyan).
      return { ...base, edges: true, swap: true, flat: true, background: '#ffffff' };
    case 'lines':
      return { ...base, edges: true, swap: true, flat: true, background: '#ffffff' };
    case 'handdrawn':
      return { ...base, edges: true, swap: true, shadows: false, flat: true, sketch: true, background: '#fbf8f1' };
    case 'watercolor':
      // Pencil lines under the paint (Chief Architect's "Hand Drawn Lines on Top").
      return { ...base, edges: true };
    case 'duotone':
    case 'standard':
    case 'pbr':
    default:
      return base;
  }
}

type Mats = THREE.Material | THREE.Material[];

interface EdgeBucket {
  key: string;
  sources: THREE.Object3D[];
  hash: number;
  segs: number[];
  line?: LineSegments2;
}

interface CachedEdges {
  hash: number;
  segs: number[];
  sketch?: { sig: string; segs: number[] };
}

/** Average colour of a texture image (Chief's "Material Color"), cached per texture. */
const avgCache = new Map<string, THREE.Color | null>();
function textureColor(tex: THREE.Texture | null | undefined): THREE.Color | null {
  if (!tex) return null;
  const hit = avgCache.get(tex.uuid);
  if (hit !== undefined) return hit;
  let out: THREE.Color | null = null;
  try {
    const img = tex.image as CanvasImageSource & { width?: number; height?: number };
    if (img && (img as { width?: number }).width) {
      const c = document.createElement('canvas');
      c.width = c.height = 8;
      const g = c.getContext('2d', { willReadFrequently: true });
      if (g) {
        g.drawImage(img, 0, 0, 8, 8);
        const d = g.getImageData(0, 0, 8, 8).data;
        let r = 0;
        let gg = 0;
        let b = 0;
        for (let i = 0; i < d.length; i += 4) {
          r += d[i];
          gg += d[i + 1];
          b += d[i + 2];
        }
        const n = d.length / 4;
        out = new THREE.Color().setRGB(r / n / 255, gg / n / 255, b / n / 255, THREE.SRGBColorSpace);
      }
    }
  } catch {
    out = null;
  }
  if (avgCache.size >= 512) avgCache.clear();
  avgCache.set(tex.uuid, out);
  return out;
}

/** The colour of a material without its textures (linear). */
export function materialColor(m: THREE.Material): THREE.Color {
  const s = m as THREE.MeshStandardMaterial;
  const c = s.color ? s.color.clone() : new THREE.Color(1, 1, 1);
  const t = textureColor(s.map);
  if (t) c.multiply(t);
  return c;
}

/** Uniforms shared by every non-photoreal material (Vector View, Technical Illustration). */
const npr = {
  nprMode: { value: 0 },
  nprContrast: { value: 1 },
  nprShadow: { value: 0.55 },
  nprWarm: { value: new THREE.Color('#f6c66a') },
  nprCool: { value: new THREE.Color('#5f86c7') },
  nprWarmBlend: { value: 0.45 },
  nprCoolBlend: { value: 0.45 },
};

const NPR_PARS = /* glsl */ `
uniform float nprMode;
uniform float nprContrast;
uniform float nprShadow;
uniform vec3 nprWarm;
uniform vec3 nprCool;
uniform float nprWarmBlend;
uniform float nprCoolBlend;
`;

const NPR_MAIN = /* glsl */ `
	float nprSh = 1.0;
	#if defined( USE_SHADOWMAP ) && NUM_DIR_LIGHT_SHADOWS > 0
	nprSh = receiveShadow ? getShadow( directionalShadowMap[ 0 ], directionalLightShadows[ 0 ].shadowMapSize, directionalLightShadows[ 0 ].shadowIntensity, directionalLightShadows[ 0 ].shadowBias, directionalLightShadows[ 0 ].shadowRadius, vDirectionalShadowCoord[ 0 ] ) : 1.0;
	#endif
	vec3 nprN = normalize( normal );
	vec3 nprL = vec3( 0.0, 1.0, 0.0 );
	#if NUM_DIR_LIGHTS > 0
	nprL = directionalLights[ 0 ].direction;
	#endif
	vec3 nprBase = diffuseColor.rgb;
	vec3 nprCol;
	if ( nprMode < 0.5 ) {
		// Vector View: the material colour, shaded by orientation (a fixed light), and shadows at an intensity.
		vec3 nprW = inverseTransformDirection( nprN, viewMatrix );
		float k = nprContrast > 0.5 ? 0.66 + 0.34 * ( 0.5 + 0.5 * dot( nprW, normalize( vec3( -0.42, 0.78, 0.46 ) ) ) ) : 1.0;
		nprCol = nprBase * k * mix( 1.0, nprSh, nprShadow );
	} else {
		// Technical Illustration (Gooch): warm toward the key light, cool away from it, over a
		// lightened material colour (an illustration, not a photograph).
		float t = clamp( 0.5 + 0.5 * dot( nprN, nprL ), 0.0, 1.0 ) * mix( 1.0, nprSh, nprShadow );
		vec3 base = mix( nprBase, vec3( 1.0 ), 0.3 );
		vec3 warmC = mix( base, nprWarm, nprWarmBlend );
		vec3 coolC = mix( base * 0.78, nprCool, nprCoolBlend );
		nprCol = mix( coolC, warmC, t ) * ( 0.84 + 0.2 * t );
		vec3 nprR = reflect( -nprL, nprN );
		float spec = pow( max( dot( nprR, normalize( vViewPosition ) ), 0.0 ), 28.0 ) * nprSh;
		nprCol += vec3( 0.35 ) * spec;
	}
	gl_FragColor = vec4( nprCol, diffuseColor.a );
`;

/** `mode` fixes this material's look (0 Vector View, 1 Technical Illustration) instead of following the technique. */
function nprMaterial(color: THREE.Color, side: THREE.Side, mode?: number): THREE.MeshLambertMaterial {
  const m = new THREE.MeshLambertMaterial({ color, side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  m.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, npr, mode === undefined ? {} : { nprMode: { value: mode } });
    shader.fragmentShader = shader.fragmentShader.replace('#include <common>', `#include <common>\n${NPR_PARS}`).replace('#include <opaque_fragment>', NPR_MAIN);
  };
  m.customProgramCacheKey = () => 'technique-npr';
  return m;
}

export class TechniqueController {
  current: TechniqueId = 'standard';
  /** True while the path tracer owns the view (standard materials, no overlays). */
  private suspended = false;
  private swapped = new Map<THREE.Mesh, { mats: Mats; cast: boolean }>();
  private groundOrig: Mats | null = null;
  private readonly edges = new THREE.Group();
  private buckets: EdgeBucket[] = [];
  private lineMat = new LineMaterial({ color: 0x1d1d1d, linewidth: 1.25, worldUnits: false });
  private sketchMat = new LineMaterial({ color: 0x2b2b2b, linewidth: 1.5, worldUnits: false, transparent: true, opacity: 0.9 });
  private cache = new Map<string, THREE.Material>();
  private edgeCache = new Map<string, CachedEdges>();
  private appliedSig = '';
  private structSig = '';
  /** Time the last edge build took (ms), for diagnostics. */
  lastEdgeMs = 0;

  constructor(
    private app: App,
    private sun: SunController,
    private settings: () => RenderSettings,
  ) {
    this.edges.name = 'technique-edges';
    // Lines sit exactly on the surfaces' edges: pull them a little toward the camera so they win the
    // depth test against materials that are not offset (Watercolor and Hand Drawn Lines on Top keep
    // the standard materials; a roof's hips and ridges were lost in the wash).
    for (const m of [this.lineMat, this.sketchMat]) {
      m.polygonOffset = true;
      m.polygonOffsetFactor = -1;
      m.polygonOffsetUnits = -4;
    }
    app.view3d.scene.add(this.edges);
    app.view3d.onRebuild.push(() => this.onRebuild());
    app.view3d.frameHooks.push(() => this.syncVisibility());
  }

  get technique(): TechniqueId {
    return this.current;
  }

  /** Effective technique (Standard while the path tracer runs). */
  private get active(): TechniqueId {
    return this.suspended ? 'standard' : this.current;
  }

  traits(): TechniqueTraits {
    return techniqueTraits(this.active);
  }

  /** Hand drawn strokes are on (Hand Drawn Lines, or Hand Drawn Lines on Top). */
  private sketchOn(r: RenderSettings): boolean {
    const t = this.active;
    return t === 'handdrawn' || (r.handDrawnOnTop && HAND_DRAWN_ON_TOP.has(t));
  }

  /** Switch technique (the view's settings hold the choice). */
  set(id: TechniqueId): void {
    if (id === this.current) return;
    this.current = id;
    this.reapply();
  }

  suspend(on: boolean): void {
    if (this.suspended === on) return;
    this.suspended = on;
    this.reapply();
  }

  /** Remove and re-add everything for the current model. */
  reapply(): void {
    this.restore();
    this.apply();
    this.pruneCache();
  }

  private onRebuild(): void {
    // The old meshes are gone (their geometry was disposed): forget them.
    this.swapped.clear();
    this.clearLines();
    this.groundOrig = null;
    this.apply();
    this.pruneCache();
  }

  private pruneCache(): void {
    if (this.cache.size <= 128) return;
    const used = new Set<THREE.Material>();
    for (const mesh of this.swapped.keys()) {
      const m = mesh.material;
      if (Array.isArray(m)) for (const x of m) used.add(x);
      else used.add(m);
    }
    for (const [key, m] of this.cache) {
      if (used.has(m)) continue;
      m.dispose();
      this.cache.delete(key);
    }
  }

  /** Called when the view's settings change: update colours, rebuild what depends on the settings. */
  settingsChanged(): void {
    const r = this.settings();
    const struct = JSON.stringify([r.opaqueGlass, r.clayUseMaterial, this.sketchOn(r), r.hdExtend, r.hdAmplitude, r.hdFrequency]);
    if (struct !== this.structSig) {
      this.structSig = struct;
      this.reapply();
      return;
    }
    const sig = JSON.stringify([r.glassColor, r.glassOpacity, r.clayColor, r.lineWidth, r.warmColor, r.coolColor, r.warmBlend, r.coolBlend, r.shadowIntensity, r.shadingContrast, r.hdColor, r.hdThickness]);
    if (sig === this.appliedSig) return;
    this.appliedSig = sig;
    this.updateMaterials(r);
  }

  /** The material a mesh really has (techniques swap them for display). */
  originalMaterial(mesh: THREE.Mesh): Mats {
    return this.swapped.get(mesh)?.mats ?? mesh.material;
  }

  // ---------------------------------------------------------------- materials

  private mat(key: string, make: () => THREE.Material): THREE.Material {
    let m = this.cache.get(key);
    if (!m) {
      m = make();
      m.name = `technique:${key}`;
      this.cache.set(key, m);
    }
    return m;
  }

  /** Update shared technique materials and uniforms from the view's settings. */
  private updateMaterials(r: RenderSettings): void {
    // Cache keys are "<name>" or "<name>:<side>".
    const set = (name: string, fn: (m: THREE.Material) => void): void => {
      for (const [key, m] of this.cache) if (key === name || key.startsWith(`${name}:`)) fn(m);
    };
    set('clay', (m) => (m as THREE.MeshStandardMaterial).color.set(r.clayColor));
    set('glass-shell', (m) => {
      (m as THREE.MeshBasicMaterial).color.set(r.glassColor);
      m.opacity = r.glassOpacity;
    });
    set('glass-object', (m) => (m as THREE.MeshBasicMaterial).color.set(new THREE.Color(r.glassColor).lerp(new THREE.Color('#ffffff'), 0.72)));
    npr.nprMode.value = this.active === 'technical' ? 1 : 0;
    npr.nprContrast.value = r.shadingContrast ? 1 : 0;
    npr.nprShadow.value = this.active === 'technical' ? Math.max(r.shadowIntensity, 0.35) : r.shadowIntensity;
    npr.nprWarm.value.set(r.warmColor);
    npr.nprCool.value.set(r.coolColor);
    npr.nprWarmBlend.value = r.warmBlend;
    npr.nprCoolBlend.value = r.coolBlend;
    this.styleLines(r);
  }

  /** The replacement for one original material (null = keep it). */
  private replacement(orig: THREE.Material, layer: string, r: RenderSettings): THREE.Material | null {
    const glass = isGlassy(orig);
    const side = orig.side;
    const k = (s: string): string => `${s}:${side}`;
    switch (this.active) {
      case 'clay':
        if (glass)
          return this.mat(k('clay-glass'), () => new THREE.MeshStandardMaterial({ color: '#e6eef3', roughness: 0.05, transparent: true, opacity: 0.3, depthWrite: false, side }));
        if (isEmissive(orig))
          return this.mat(k('clay-light'), () => new THREE.MeshStandardMaterial({ color: '#ffffff', emissive: '#fff4dc', emissiveIntensity: 1.2, side }));
        // Use Material Color: each material's own color, matte and without its textures.
        if (r.clayUseMaterial)
          return this.mat(`clay-mat:${orig.uuid}:${side}`, () => new THREE.MeshStandardMaterial({ color: materialColor(orig), roughness: 0.9, metalness: 0, side }));
        return this.mat(k('clay'), () => new THREE.MeshStandardMaterial({ color: r.clayColor, roughness: 0.9, metalness: 0, side }));
      case 'glass': {
        if (SHELL_LAYERS.has(layer) || glass)
          return this.mat('glass-shell', () =>
            new THREE.MeshBasicMaterial({
              color: r.glassColor,
              transparent: true,
              opacity: r.glassOpacity,
              depthWrite: false,
              side: THREE.DoubleSide,
            }),
          );
        return this.mat(k('glass-object'), () => {
          const c = new THREE.Color(r.glassColor).lerp(new THREE.Color('#ffffff'), 0.72);
          return new THREE.MeshBasicMaterial({ color: c, side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
        });
      }
      case 'technical':
      case 'lines': {
        if (glass && !r.opaqueGlass)
          return this.mat(k('npr-glass'), () => new THREE.MeshBasicMaterial({ color: '#dde8f2', transparent: true, opacity: 0.3, depthWrite: false, side }));
        if (isEmissive(orig)) return this.mat(k('npr-light'), () => new THREE.MeshBasicMaterial({ color: '#fff6dc', side }));
        return this.mat(`npr:${orig.uuid}:${side}`, () => nprMaterial(glass ? new THREE.Color('#9fb6c9') : materialColor(orig), side));
      }
      case 'handdrawn':
        if (glass && !r.opaqueGlass)
          return this.mat(k('hd-glass'), () => new THREE.MeshBasicMaterial({ color: '#eef3f8', transparent: true, opacity: 0.25, depthWrite: false, side }));
        return this.mat(k('hd'), () => new THREE.MeshBasicMaterial({ color: '#fdfbf6', side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
      default:
        // Standard / Watercolor / Duotone: only Opaque Window/Door Glass changes materials.
        if (glass && r.opaqueGlass) return this.mat(`opaque:${orig.uuid}:${side}`, () => new THREE.MeshStandardMaterial({ color: materialColor(orig), roughness: 0.15, metalness: 0.1, side }));
        return null;
    }
  }

  private groundMaterial(): THREE.Material | null {
    switch (this.active) {
      case 'clay':
        // Keep the ground darker than the house so the model sits on it.
        return this.mat('ground-clay', () => new THREE.MeshStandardMaterial({ color: '#b9b3a6', roughness: 1 }));
      case 'glass':
        return this.mat('ground-glass', () => new THREE.MeshBasicMaterial({ color: '#f3f6fa' }));
      case 'technical':
        // A neutral paper-like ground that still shows the shadows.
        return this.mat('ground-ti', () => nprMaterial(new THREE.Color('#f1efe8'), THREE.FrontSide, 0));
      case 'lines':
        return this.mat('ground-lines', () => nprMaterial(new THREE.Color('#ffffff'), THREE.FrontSide));
      case 'handdrawn':
        return this.mat('ground-hd', () => new THREE.MeshBasicMaterial({ color: '#fbf8f1' }));
      default:
        return null;
    }
  }

  // ---------------------------------------------------------------- apply / restore

  private apply(): void {
    const v = this.app.view3d;
    const r = this.settings();
    const t = this.traits();
    this.appliedSig = '';
    this.structSig = JSON.stringify([r.opaqueGlass, r.clayUseMaterial, this.sketchOn(r), r.hdExtend, r.hdAmplitude, r.hdFrequency]);
    // Background / sky.
    this.sun.forceBackground = t.background;
    this.sun.skyAllowed = !t.background;
    this.sun.ambientScale = t.ambient;
    this.sun.invalidate();
    const tech = this.active;
    const swapAny = t.swap || r.opaqueGlass;
    if (swapAny) {
      v.root.traverse((o) => {
        const mesh = o as THREE.Mesh;
        if (!mesh.isMesh || (mesh.userData as { isLight?: boolean }).isLight) return;
        const layer = (mesh.userData as MeshMeta).layer ?? '';
        const orig = mesh.material;
        let changed = false;
        const next = Array.isArray(orig)
          ? orig.map((m) => {
              const rep = this.replacement(m, layer, r);
              if (rep) changed = true;
              return rep ?? m;
            })
          : (() => {
              const rep = this.replacement(orig, layer, r);
              if (rep) changed = true;
              return rep ?? orig;
            })();
        if (!changed) return;
        this.swapped.set(mesh, { mats: orig, cast: mesh.castShadow });
        mesh.material = next;
        if (tech === 'glass') mesh.castShadow = false;
      });
    }
    const ground = this.groundMaterial();
    if (ground) {
      if (!this.groundOrig) this.groundOrig = v.ground.material;
      v.ground.material = ground;
    }
    this.updateMaterials(r);
    if (t.edges || this.sketchOn(r)) this.buildEdges(r);
  }

  private restore(): void {
    for (const [mesh, orig] of this.swapped) {
      mesh.material = orig.mats;
      mesh.castShadow = orig.cast;
    }
    this.swapped.clear();
    if (this.groundOrig) {
      // Re-resolve: materials may have been re-created since (painting the ground, material library updates).
      this.app.view3d.ground.material = getMaterial(this.app.store.data.materials['ground'] ?? 'ground-grass');
      this.groundOrig = null;
    }
    this.clearLines();
  }

  // ---------------------------------------------------------------- edges

  private clearLines(): void {
    for (const b of this.buckets) {
      if (b.line) {
        this.edges.remove(b.line);
        b.line.geometry.dispose();
      }
    }
    this.buckets = [];
  }

  /** Line colour, opacity and weight for the technique. */
  private styleLines(r: RenderSettings): void {
    const m = this.lineMat;
    const tech = this.active;
    m.linewidth = r.lineWidth;
    // Glass House lines are drawn opaque, before the see-through faces: in the transparent pass the
    // faces of the roof (drawn in no reliable order) hid its hip and ridge lines.
    const transparent = tech === 'watercolor';
    if (m.transparent !== transparent) {
      m.transparent = transparent;
      m.needsUpdate = true;
    }
    // Watercolor: pencil lines under the wash, strong enough to keep hips and ridges readable.
    m.opacity = tech === 'watercolor' ? 0.72 : 1;
    if (tech === 'glass') m.color.set(new THREE.Color(r.glassColor).multiplyScalar(0.55));
    else if (tech === 'watercolor') m.color.set('#4a4339');
    else if (tech === 'clay') m.color.set('#a39d92');
    else m.color.set(tech === 'lines' ? '#1a1a1a' : '#202020');
    this.sketchMat.color.set(r.hdColor);
    this.sketchMat.opacity = tech === 'handdrawn' ? 0.92 : 0.8;
  }

  /** Recompute edge lines (e.g. after walls were hidden or shown for the camera). */
  refreshEdges(): void {
    const r = this.settings();
    if (this.traits().edges || this.sketchOn(r)) this.buildEdges(r);
  }

  private buildEdges(r: RenderSettings): void {
    const t0 = performance.now();
    this.clearLines();
    this.styleLines(r);
    const sketch = this.sketchOn(r);
    const byKey = new Map<string, THREE.Mesh[]>();
    this.app.view3d.root.updateMatrixWorld(true);
    this.app.view3d.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const meta = mesh.userData as MeshMeta & { isLight?: boolean; noEdges?: boolean };
      if (meta.isLight || meta.noEdges || NO_EDGE_LAYERS.has(meta.layer ?? '') || isHiddenByView(mesh)) return;
      const orig = this.originalMaterial(mesh);
      const list = Array.isArray(orig) ? orig : [orig];
      if (list.length && list.every((m) => isGlassy(m))) return;
      const geo = mesh.geometry;
      const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
      if (!pos) return;
      const verts = geo.getIndex()?.count ?? pos.count;
      const inst = mesh as THREE.InstancedMesh;
      const count = inst.isInstancedMesh ? inst.count : 1;
      // Keep huge instanced sets (framing, foliage) from flooding the overlay.
      if (count * verts > 1_500_000) return;
      const key = `${meta.layer ?? ''}|${meta.levelId ?? ''}`;
      let l = byKey.get(key);
      if (!l) byKey.set(key, (l = []));
      l.push(mesh);
    });
    const seen = new Set<string>();
    const sketchSig = JSON.stringify([r.hdExtend, r.hdAmplitude, r.hdFrequency]);
    for (const [key, meshes] of byKey) {
      seen.add(key);
      const tris = worldTriangles(meshes);
      const hash = hashFloats(tris);
      let c = this.edgeCache.get(key);
      if (!c || c.hash !== hash) {
        c = { hash, segs: featureEdges(tris, 30) };
        this.edgeCache.set(key, c);
      }
      let segs = c.segs;
      if (sketch && segs.length) {
        if (!c.sketch || c.sketch.sig !== sketchSig) {
          c.sketch = { sig: sketchSig, segs: sketchSegments(segs, { extend: r.hdExtend, amplitude: r.hdAmplitude, frequency: r.hdFrequency, seed: hash }) };
        }
        segs = c.sketch.segs;
      }
      if (!segs.length) continue;
      const geo = new LineSegmentsGeometry();
      geo.setPositions(segs);
      const line = new LineSegments2(geo, sketch ? this.sketchMat : this.lineMat);
      // Screen-space AO (GTAOPass) hides lines by this flag; ray tracing never sees overlays.
      (line as unknown as { isLine2: boolean }).isLine2 = true;
      line.frustumCulled = false;
      line.renderOrder = 2;
      line.userData.techniqueOverlay = true;
      this.edges.add(line);
      this.buckets.push({ key, sources: meshes, hash, segs, line });
    }
    // Forget groups that no longer exist (deleted floors, layers).
    for (const k of [...this.edgeCache.keys()]) if (!seen.has(k)) this.edgeCache.delete(k);
    this.syncVisibility();
    this.lastEdgeMs = performance.now() - t0;
  }

  /** Edge overlays follow their meshes' visibility (layers, levels above, ceilings). */
  private syncVisibility(): void {
    for (const b of this.buckets) {
      if (!b.line) continue;
      let shown = false;
      for (let i = 0; i < b.sources.length; i++) {
        if (isShown(b.sources[i])) {
          shown = true;
          break;
        }
      }
      b.line.visible = shown;
    }
  }

  /** Before each render: line widths are in pixels of the target being drawn. */
  beforeRender(renderer: THREE.WebGLRenderer): void {
    if (!this.buckets.length) return;
    const size = renderer.getDrawingBufferSize(new THREE.Vector2());
    this.lineMat.resolution.set(size.x, size.y);
    this.sketchMat.resolution.set(size.x, size.y);
    const host = renderer.domElement.parentElement;
    const cssH = host?.clientHeight || size.y;
    // Keep lines the same weight relative to the image when capturing at a larger size.
    const r = this.settings();
    const scale = Math.max(1, size.y / Math.max(1, cssH));
    const k = this.active === 'watercolor' ? 0.8 : this.active === 'clay' ? 0.7 : 1;
    this.lineMat.linewidth = r.lineWidth * k * scale;
    this.sketchMat.linewidth = r.hdThickness * scale;
  }

  get hasOverlays(): boolean {
    return this.buckets.length > 0;
  }

  /** Hide or show the edge overlays (e.g. while ray tracing). */
  setOverlaysVisible(on: boolean): void {
    this.edges.visible = on;
  }
}

function isEmissive(m: THREE.Material): boolean {
  const s = m as THREE.MeshStandardMaterial;
  if (!s.emissive) return false;
  const e = s.emissive;
  return Math.max(e.r, e.g, e.b) * (s.emissiveIntensity ?? 1) > 0.45;
}
