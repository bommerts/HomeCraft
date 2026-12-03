// Reflections in Mirrors (Chief Architect [M p.1203]: 3D > Camera View
// Options > Toggle Reflections). A flat surface with a Mirror material shows
// the reflection of the scene in perspective views whose technique shows
// material textures (Standard, Watercolor, Duotone; Physically Based traces
// reflections itself). A mirror cannot show another mirror's reflection.
//
// Each mirror face found in the built model gets a planar reflector (three's
// Reflector: the scene rendered from the mirrored camera) laid just in front
// of it. Reflectors live outside the model (no edges, picking or ray tracing)
// and follow their source mesh's visibility.

import * as THREE from 'three';
import { Reflector } from 'three/examples/jsm/objects/Reflector.js';
import type { App } from '../../core/app';
import { isShown, isHiddenByView } from './meshdata';

/** A mirror material: the library's Mirror, or anything polished and fully metallic. */
export function isMirrorMaterial(m: THREE.Material | null | undefined): boolean {
  if (!m) return false;
  if (m.name === 'mirror' || /(^|[-_:])mirror($|[-_:])/i.test(m.name)) return true;
  const s = m as THREE.MeshStandardMaterial;
  return !m.transparent && (s.metalness ?? 0) >= 0.9 && (s.roughness ?? 1) <= 0.05;
}

export interface MirrorPlane {
  /** Centre of the face and its outward normal (world). */
  center: THREE.Vector3;
  normal: THREE.Vector3;
  /** In-plane axes (u horizontal when the face is vertical) and the face's extent along them. */
  u: THREE.Vector3;
  v: THREE.Vector3;
  width: number;
  height: number;
  area: number;
}

/**
 * The flat faces of a triangle soup (world positions, 9 numbers per
 * triangle): triangles are grouped by normal and plane, and each group large
 * enough to matter becomes a rectangle (the box sides of a thin mirror are
 * dropped).
 */
export function mirrorPlanes(tris: ArrayLike<number>, minArea = 16): MirrorPlane[] {
  interface Cluster {
    n: THREE.Vector3;
    d: number;
    area: number;
    tris: number[];
  }
  const clusters: Cluster[] = [];
  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();
  const n = new THREE.Vector3();
  for (let i = 0; i + 8 < tris.length; i += 9) {
    a.set(tris[i], tris[i + 1], tris[i + 2]);
    b.set(tris[i + 3], tris[i + 4], tris[i + 5]);
    c.set(tris[i + 6], tris[i + 7], tris[i + 8]);
    n.subVectors(b, a).cross(c.clone().sub(a));
    const len = n.length();
    if (len < 1e-9) continue;
    const area = len / 2;
    n.divideScalar(len);
    const d = n.dot(a);
    let cl = clusters.find((x) => x.n.dot(n) > 0.995 && Math.abs(x.d - d) < 0.25);
    if (!cl) clusters.push((cl = { n: n.clone(), d, area: 0, tris: [] }));
    cl.area += area;
    cl.tris.push(i);
  }
  const max = clusters.reduce((m, x) => Math.max(m, x.area), 0);
  const out: MirrorPlane[] = [];
  for (const cl of clusters) {
    if (cl.area < minArea || cl.area < max * 0.25) continue;
    const normal = cl.n.clone().normalize();
    const up = new THREE.Vector3(0, 1, 0);
    const u = Math.abs(normal.y) > 0.9 ? new THREE.Vector3(1, 0, 0) : up.clone().cross(normal).normalize();
    const v = normal.clone().cross(u).normalize();
    let u0 = Infinity;
    let u1 = -Infinity;
    let v0 = Infinity;
    let v1 = -Infinity;
    const p = new THREE.Vector3();
    for (const i of cl.tris) {
      for (let k = 0; k < 3; k++) {
        p.set(tris[i + k * 3], tris[i + k * 3 + 1], tris[i + k * 3 + 2]);
        const pu = p.dot(u);
        const pv = p.dot(v);
        u0 = Math.min(u0, pu);
        u1 = Math.max(u1, pu);
        v0 = Math.min(v0, pv);
        v1 = Math.max(v1, pv);
      }
    }
    const width = u1 - u0;
    const height = v1 - v0;
    if (width < 1 || height < 1) continue;
    const center = u
      .clone()
      .multiplyScalar((u0 + u1) / 2)
      .addScaledVector(v, (v0 + v1) / 2)
      .addScaledVector(normal, cl.d);
    out.push({ center, normal, u, v, width, height, area: cl.area });
  }
  return out;
}

/** Mirror tint: a silvered mirror reflects about 90% of the light, slightly warm. */
const MirrorShader = {
  name: 'MirrorShader',
  uniforms: {
    color: { value: null as THREE.Color | null },
    tDiffuse: { value: null as THREE.Texture | null },
    textureMatrix: { value: null as THREE.Matrix4 | null },
  },
  vertexShader: /* glsl */ `
    uniform mat4 textureMatrix;
    varying vec4 vUv;
    #include <common>
    #include <logdepthbuf_pars_vertex>
    #include <clipping_planes_pars_vertex>
    void main() {
      vUv = textureMatrix * vec4( position, 1.0 );
      #include <begin_vertex>
      #include <project_vertex>
      #include <logdepthbuf_vertex>
      #include <clipping_planes_vertex>
    }`,
  fragmentShader: /* glsl */ `
    uniform vec3 color;
    uniform sampler2D tDiffuse;
    varying vec4 vUv;
    #include <logdepthbuf_pars_fragment>
    #include <clipping_planes_pars_fragment>
    void main() {
      #include <clipping_planes_fragment>
      #include <logdepthbuf_fragment>
      vec4 base = texture2DProj( tDiffuse, vUv );
      gl_FragColor = vec4( base.rgb * color, 1.0 );
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
    }`,
};

const MAX_MIRRORS = 8;

interface Entry {
  reflector: Reflector;
  source: THREE.Mesh;
}

export class MirrorReflections {
  private readonly group = new THREE.Group();
  private entries: Entry[] = [];
  private builtFor = '';
  /** True while one mirror renders its reflection (no mirror inside a mirror). */
  private rendering = false;

  constructor(private app: App) {
    this.group.name = 'mirror-reflections';
    this.group.userData.techniqueOverlay = true;
    app.view3d.scene.add(this.group);
    app.view3d.onRebuild.push(() => {
      this.clear();
      this.builtFor = '';
    });
  }

  /** Show reflections (or not) for this frame; finds the mirrors after each rebuild. */
  update(enabled: boolean): void {
    const v = this.app.view3d;
    if (!enabled) {
      if (this.entries.length) {
        this.clear();
        this.builtFor = '';
      }
      this.group.visible = false;
      return;
    }
    const key = v.root.uuid;
    if (key !== this.builtFor) this.rebuild();
    this.group.visible = this.entries.length > 0;
    for (const e of this.entries) e.reflector.visible = isShown(e.source) && !isHiddenByView(e.source);
  }

  private clear(): void {
    for (const e of this.entries) {
      this.group.remove(e.reflector);
      e.reflector.geometry.dispose();
      e.reflector.dispose();
    }
    this.entries = [];
  }

  private rebuild(): void {
    this.clear();
    const v = this.app.view3d;
    this.builtFor = v.root.uuid;
    v.root.updateMatrixWorld(true);
    const found: { plane: MirrorPlane; source: THREE.Mesh }[] = [];
    v.root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh || (mesh as THREE.InstancedMesh).isInstancedMesh) return;
      const tris = mirrorTriangles(mesh);
      if (!tris.length) return;
      for (const plane of mirrorPlanes(tris)) found.push({ plane, source: mesh });
    });
    found.sort((a, b) => b.plane.area - a.plane.area);
    const size = Math.min(1024, Math.max(256, v.renderer.getDrawingBufferSize(new THREE.Vector2()).y));
    for (const { plane, source } of found.slice(0, MAX_MIRRORS)) {
      const r = new Reflector(new THREE.PlaneGeometry(plane.width, plane.height), {
        textureWidth: size,
        textureHeight: size,
        color: new THREE.Color(0.9, 0.9, 0.88),
        shader: MirrorShader,
        clipBias: 0.003,
        multisample: 4,
      });
      const basis = new THREE.Matrix4().makeBasis(plane.u, plane.v, plane.normal);
      r.quaternion.setFromRotationMatrix(basis);
      r.position.copy(plane.center).addScaledVector(plane.normal, 0.06);
      r.userData.techniqueOverlay = true;
      r.userData.mirrorOf = source.uuid;
      // Section cuts and the Cross Section Slider clip the mirror like the rest of the model.
      (r.material as THREE.ShaderMaterial).clipping = true;
      const own = r.onBeforeRender;
      r.onBeforeRender = (renderer, scene, camera, geometry, material, group) => {
        // Not inside another mirror's pass, nor in passes that draw with one material (AO normals, poché).
        if (this.rendering || (scene as THREE.Scene).overrideMaterial) return;
        this.rendering = true;
        this.group.visible = false;
        // The mirror's own glass sits just behind the reflecting plane, too close for the oblique
        // near plane to clip reliably: leave it out of its reflection.
        const shown = source.visible;
        source.visible = false;
        try {
          own.call(r, renderer, scene, camera, geometry, material, group);
        } finally {
          source.visible = shown;
          this.group.visible = true;
          this.rendering = false;
        }
      };
      this.group.add(r);
      this.entries.push({ reflector: r, source });
    }
  }

  /** Number of mirror surfaces with a reflection (diagnostics, tests). */
  get count(): number {
    return this.entries.length;
  }
}

/** World triangles of a mesh's mirror material groups. */
function mirrorTriangles(mesh: THREE.Mesh): number[] {
  const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  if (!mats.some((m) => isMirrorMaterial(m))) return [];
  const geo = mesh.geometry;
  const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
  if (!pos) return [];
  const index = geo.getIndex();
  const count = index ? index.count : pos.count;
  const ranges: [number, number][] = [];
  if (Array.isArray(mesh.material) && geo.groups.length) {
    for (const g of geo.groups) if (isMirrorMaterial(mats[g.materialIndex ?? 0])) ranges.push([g.start, Math.min(count, g.start + g.count)]);
  } else ranges.push([0, count]);
  const out: number[] = [];
  const p = new THREE.Vector3();
  for (const [s, e] of ranges) {
    for (let j = s; j + 2 < e; j += 3) {
      for (let k = 0; k < 3; k++) {
        const i = index ? index.getX(j + k) : j + k;
        p.fromBufferAttribute(pos, i).applyMatrix4(mesh.matrixWorld);
        out.push(p.x, p.y, p.z);
      }
    }
  }
  return out;
}
