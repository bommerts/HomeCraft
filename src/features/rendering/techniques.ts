// Rendering techniques (Chief Architect's 3D > Rendering Techniques):
//   Standard               the materials as built
//   Clay                   every surface one matte colour (with ambient occlusion)
//   Glass House            shell (walls, floors, roof...) see-through in one tint, objects solid, edge lines
//   Technical Illustration white shaded faces with black feature edges and shadows
//   Line Drawing           white faces, black edges, no shading or shadows
//   Watercolor             standard materials + a painterly post-process (postfx.ts)
//
// Techniques swap the materials of the built model's meshes (the originals
// are restored when leaving) and add edge-line overlays built with
// EdgesGeometry. Both are re-applied after every 3D rebuild.

import * as THREE from 'three';
import { LineMaterial } from 'three/examples/jsm/lines/LineMaterial.js';
import { LineSegments2 } from 'three/examples/jsm/lines/LineSegments2.js';
import { LineSegmentsGeometry } from 'three/examples/jsm/lines/LineSegmentsGeometry.js';
import type { App } from '../../core/app';
import { getMaterial } from '../../core/materials';
import type { MeshMeta } from '../../core/registry';
import { featureEdges } from './edges';
import { renderOf, type RenderSettings, type TechniqueId } from './settings';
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

export interface TechniqueTraits {
  edges: boolean;
  /** Replace materials (false for Standard and Watercolor). */
  swap: boolean;
  shadows: boolean;
  /** Plain background that replaces the sky, or null. */
  background: string | null;
  /** Tone mapping off (flat, unlit techniques must stay pure white). */
  flat: boolean;
  /** Always uses ambient occlusion. */
  ao: boolean;
}

export function techniqueTraits(id: TechniqueId): TechniqueTraits {
  switch (id) {
    case 'clay':
      return { edges: false, swap: true, shadows: true, background: null, flat: false, ao: true };
    case 'glass':
      return { edges: true, swap: true, shadows: false, background: '#f3f6fa', flat: true, ao: false };
    case 'technical':
      return { edges: true, swap: true, shadows: true, background: null, flat: false, ao: false };
    case 'lines':
      return { edges: true, swap: true, shadows: false, background: '#ffffff', flat: true, ao: false };
    case 'watercolor':
      // Pencil lines under the paint (Chief Architect's "Hand Drawn Lines on Top").
      return { edges: true, swap: false, shadows: true, background: null, flat: false, ao: false };
    case 'standard':
    default:
      return { edges: false, swap: false, shadows: true, background: null, flat: false, ao: false };
  }
}

type Mats = THREE.Material | THREE.Material[];

interface EdgeBucket {
  sources: THREE.Object3D[];
  positions: number[];
  line?: LineSegments2;
}

function isShown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}

function isGlassy(m: THREE.Material): boolean {
  const s = m as THREE.MeshPhysicalMaterial;
  return (m.transparent && m.opacity < 0.95) || (s.transmission ?? 0) > 0.2;
}

function isEmissive(m: THREE.Material): boolean {
  const s = m as THREE.MeshStandardMaterial;
  if (!s.emissive) return false;
  const e = s.emissive;
  return Math.max(e.r, e.g, e.b) * (s.emissiveIntensity ?? 1) > 0.45;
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
  private cache = new Map<string, THREE.Material>();
  private shadowsWere: boolean | null = null;
  private appliedSig = '';

  constructor(
    private app: App,
    private sun: SunController,
  ) {
    this.edges.name = 'technique-edges';
    app.view3d.scene.add(this.edges);
    app.view3d.onRebuild.push(() => this.onRebuild());
    app.view3d.frameHooks.push(() => this.syncVisibility());
    app.store.onChange(() => this.refreshIfSettingsChanged());
  }

  get technique(): TechniqueId {
    return this.current;
  }

  traits(): TechniqueTraits {
    return techniqueTraits(this.suspended ? 'standard' : this.current);
  }

  /** Switch technique (the caller stores it in the plan's render settings). */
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
  }

  private onRebuild(): void {
    // The old meshes are gone (their geometry was disposed): forget them.
    this.swapped.clear();
    this.clearEdges();
    this.groundOrig = null;
    this.apply();
  }

  private refreshIfSettingsChanged(): void {
    const r = renderOf(this.app.store.data);
    const sig = JSON.stringify([r.glassColor, r.glassOpacity, r.clayColor, r.lineWidth]);
    if (sig === this.appliedSig) return;
    this.appliedSig = sig;
    this.updateMaterials(r);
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

  /** Update shared technique materials from the render settings. */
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
    this.styleLines(r);
  }

  /** The replacement for one original material. */
  private replacement(orig: THREE.Material, layer: string, r: RenderSettings): THREE.Material {
    const glass = isGlassy(orig);
    const side = orig.side;
    const k = (s: string): string => `${s}:${side}`;
    switch (this.current) {
      case 'clay':
        if (glass)
          return this.mat(k('clay-glass'), () => new THREE.MeshStandardMaterial({ color: '#e6eef3', roughness: 0.05, transparent: true, opacity: 0.3, depthWrite: false, side }));
        if (isEmissive(orig))
          return this.mat(k('clay-light'), () => new THREE.MeshStandardMaterial({ color: '#ffffff', emissive: '#fff4dc', emissiveIntensity: 1.2, side }));
        return this.mat(k('clay'), () => new THREE.MeshStandardMaterial({ color: r.clayColor, roughness: 0.92, metalness: 0, side }));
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
        if (glass)
          return this.mat(k('ti-glass'), () => new THREE.MeshBasicMaterial({ color: '#dde8f2', transparent: true, opacity: 0.35, depthWrite: false, side }));
        return this.mat(k('ti'), () => new THREE.MeshLambertMaterial({ color: '#ffffff', side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
      case 'lines':
      default:
        if (glass)
          return this.mat(k('lines-glass'), () => new THREE.MeshBasicMaterial({ color: '#eef3f8', transparent: true, opacity: 0.2, depthWrite: false, side }));
        return this.mat(k('lines'), () => new THREE.MeshBasicMaterial({ color: '#ffffff', side, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }));
    }
  }

  private groundMaterial(): THREE.Material {
    switch (this.current) {
      case 'clay':
        return this.mat('ground-clay', () => new THREE.MeshStandardMaterial({ color: '#c9c5bc', roughness: 1 }));
      case 'glass':
        return this.mat('ground-glass', () => new THREE.MeshBasicMaterial({ color: '#f3f6fa' }));
      case 'technical':
        return this.mat('ground-ti', () => new THREE.MeshLambertMaterial({ color: '#efeee9' }));
      default:
        return this.mat('ground-lines', () => new THREE.MeshBasicMaterial({ color: '#ffffff' }));
    }
  }

  // ---------------------------------------------------------------- apply / restore

  private apply(): void {
    const v = this.app.view3d;
    const r = renderOf(this.app.store.data);
    const t = this.traits();
    this.appliedSig = '';
    this.refreshIfSettingsChanged();
    // Background / sky and tone mapping.
    this.sun.forceBackground = t.background;
    this.sun.skyAllowed = !t.background;
    this.sun.invalidate();
    // Shadows.
    if (!t.shadows) {
      if (this.shadowsWere === null) this.shadowsWere = v.sun.castShadow;
      v.sun.castShadow = false;
    } else if (this.shadowsWere !== null) {
      v.sun.castShadow = this.shadowsWere;
      this.shadowsWere = null;
    }
    if (!t.swap) {
      if (t.edges) this.buildEdges(r);
      return;
    }
    const tech = this.current;
    v.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh || (mesh.userData as { isLight?: boolean }).isLight) return;
      const layer = (mesh.userData as MeshMeta).layer ?? '';
      const orig = mesh.material;
      this.swapped.set(mesh, { mats: orig, cast: mesh.castShadow });
      mesh.material = Array.isArray(orig) ? orig.map((m) => this.replacement(m, layer, r)) : this.replacement(orig, layer, r);
      if (tech === 'glass') mesh.castShadow = false;
    });
    if (!this.groundOrig) this.groundOrig = v.ground.material;
    v.ground.material = this.groundMaterial();
    if (t.edges) this.buildEdges(r);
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
    this.clearEdges();
  }

  // ---------------------------------------------------------------- edges

  private clearEdges(): void {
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
    const tech = this.current;
    m.linewidth = r.lineWidth;
    m.transparent = tech === 'glass' || tech === 'watercolor';
    m.opacity = tech === 'glass' ? 0.85 : tech === 'watercolor' ? 0.55 : 1;
    if (tech === 'glass') m.color.set(new THREE.Color(r.glassColor).multiplyScalar(0.55));
    else if (tech === 'watercolor') m.color.set('#4a4339');
    else m.color.set(tech === 'lines' ? '#1a1a1a' : '#202020');
  }

  private buildEdges(r: RenderSettings): void {
    this.clearEdges();
    this.styleLines(r);
    const byKey = new Map<string, EdgeBucket>();
    const v = new THREE.Vector3();
    const m4 = new THREE.Matrix4();
    this.app.view3d.root.updateMatrixWorld(true);
    this.app.view3d.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const meta = mesh.userData as MeshMeta & { isLight?: boolean; noEdges?: boolean };
      if (meta.isLight || meta.noEdges || NO_EDGE_LAYERS.has(meta.layer ?? '')) return;
      const orig = this.swapped.get(mesh)?.mats ?? mesh.material;
      const list = Array.isArray(orig) ? orig : [orig];
      if (list.length && list.every((m) => isGlassy(m))) return;
      const geo = mesh.geometry;
      const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
      if (!pos) return;
      const index = geo.getIndex();
      const verts = index ? index.count : pos.count;
      const inst = mesh as THREE.InstancedMesh;
      const count = inst.isInstancedMesh ? inst.count : 1;
      // Keep huge instanced sets (framing, foliage) from flooding the overlay.
      if (count * verts > 1_500_000) return;
      const key = `${meta.layer ?? ''}|${meta.levelId ?? ''}`;
      let b = byKey.get(key);
      if (!b) byKey.set(key, (b = { sources: [], positions: [] }));
      b.sources.push(mesh);
      for (let i = 0; i < count; i++) {
        if (inst.isInstancedMesh) {
          inst.getMatrixAt(i, m4);
          m4.premultiply(mesh.matrixWorld);
        } else m4.copy(mesh.matrixWorld);
        for (let j = 0; j < verts; j++) {
          v.fromBufferAttribute(pos, index ? index.getX(j) : j).applyMatrix4(m4);
          b.positions.push(v.x, v.y, v.z);
        }
      }
    });
    for (const b of byKey.values()) {
      const segs = featureEdges(b.positions, 30);
      b.positions = [];
      if (!segs.length) continue;
      const geo = new LineSegmentsGeometry();
      geo.setPositions(segs);
      const line = new LineSegments2(geo, this.lineMat);
      // Screen-space AO (GTAOPass) hides lines by this flag; ray tracing never sees overlays.
      (line as unknown as { isLine2: boolean }).isLine2 = true;
      line.frustumCulled = false;
      line.renderOrder = 2;
      line.userData.techniqueOverlay = true;
      b.line = line;
      this.edges.add(line);
      this.buckets.push(b);
    }
    this.syncVisibility();
  }

  /** Edge overlays follow their meshes' visibility (layers, levels above, ceilings). */
  private syncVisibility(): void {
    for (const b of this.buckets) {
      if (!b.line) continue;
      let shown = false;
      for (let i = 0; i < b.sources.length && i < 4; i++) {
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
    const host = renderer.domElement.parentElement;
    const cssH = host?.clientHeight || size.y;
    // Keep lines the same weight relative to the image when capturing at a larger size.
    const r = renderOf(this.app.store.data);
    const k = this.current === 'watercolor' ? 0.8 : 1;
    this.lineMat.linewidth = r.lineWidth * k * Math.max(1, size.y / Math.max(1, cssH));
  }

  get hasOverlays(): boolean {
    return this.buckets.length > 0;
  }

  /** Hide or show the edge overlays (e.g. while ray tracing). */
  setOverlaysVisible(on: boolean): void {
    this.edges.visible = on;
  }
}
