// Plant images (Chief: "Plant objects are actually images" [M p.1358]): a
// plant drawn as a picture on a single upright quad that turns to face the
// camera, cheap in polygons. The picture is rendered once per species,
// season, shape and variant from the procedural 3D plant in a small
// offscreen renderer (lit from the front, transparent background) and
// cached; the quad casts the plant's silhouette as its shadow.

import * as THREE from 'three';
import { getMaterial } from '../../core/materials';
import { generatePlant, type PlantOptions } from './model3d';
import type { Species } from './species';

let renderer: THREE.WebGLRenderer | null = null;
let failed = false;
const pictures = new Map<string, { canvas: HTMLCanvasElement; texture: THREE.CanvasTexture; material: THREE.MeshBasicMaterial; depth: THREE.MeshDepthMaterial }>();

/** Slots → material ids for the picture. */
export interface PictureMaterials {
  trunk: string;
  foliage: string;
  flowers: string;
}

function rendererFor(): THREE.WebGLRenderer | null {
  if (renderer || failed) return renderer;
  try {
    const canvas = document.createElement('canvas');
    renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, preserveDrawingBuffer: true });
    renderer.setClearColor(0x000000, 0);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
  } catch (err) {
    console.warn('Plant images need WebGL; showing 3D plants instead.', err);
    failed = true;
    renderer = null;
  }
  return renderer;
}

/** The picture of a plant (null without WebGL). `aspect` = height / width. */
export function plantPicture(sp: Species, aspect: number, variant: number, mats: PictureMaterials, opts: PlantOptions): { texture: THREE.CanvasTexture; material: THREE.MeshBasicMaterial; depth: THREE.MeshDepthMaterial } | null {
  const a = Math.max(0.15, Math.min(6, Math.round(aspect * 8) / 8));
  const key = `${sp.id}|${a}|${variant}|${mats.trunk}|${mats.foliage}|${mats.flowers}|${opts.bare ? 1 : 0}|${opts.noFlowers ? 1 : 0}`;
  const hit = pictures.get(key);
  if (hit) {
    pictures.delete(key);
    pictures.set(key, hit);
    return hit;
  }
  const r = rendererFor();
  if (!r) return null;
  const W = 100;
  const H = W * a;
  const g = generatePlant(sp, W, W, H, 0x9e37 + variant * 7919, opts);
  const scene = new THREE.Scene();
  const parts: [keyof PictureMaterials, (typeof g)['trunk']][] = [
    ['trunk', g.trunk],
    ['foliage', g.foliage],
    ['flowers', g.flowers],
  ];
  const owned: THREE.BufferGeometry[] = [];
  for (const [slot, arr] of parts) {
    if (!arr) continue;
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.BufferAttribute(arr.position, 3));
    geo.setAttribute('normal', new THREE.BufferAttribute(arr.normal, 3));
    // World-style UVs (inches) so textured leaf and bark materials show their pattern.
    const uv = new Float32Array((arr.position.length / 3) * 2);
    for (let k = 0, j = 0; k < arr.position.length; k += 3, j += 2) {
      uv[j] = arr.position[k] + arr.position[k + 2] * 0.5;
      uv[j + 1] = arr.position[k + 1];
    }
    geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
    owned.push(geo);
    scene.add(new THREE.Mesh(geo, getMaterial(mats[slot])));
  }
  scene.add(new THREE.HemisphereLight(0xf4f8ff, 0x55603f, 1.7));
  const sun = new THREE.DirectionalLight(0xfff6e8, 2.2);
  sun.position.set(-60, 160, 140);
  scene.add(sun);
  const pxW = 256;
  const pxH = Math.max(64, Math.min(1024, Math.round(pxW * a)));
  // Front view, the frustum from the plant's base (y = 0) to its top.
  const cam = new THREE.OrthographicCamera(-W / 2, W / 2, H, 0, 0.1, 2000);
  cam.position.set(0, 0, 500);
  cam.lookAt(0, 0, 0);
  cam.updateProjectionMatrix();
  r.setSize(pxW, pxH, false);
  r.render(scene, cam);
  const canvas = document.createElement('canvas');
  canvas.width = pxW;
  canvas.height = pxH;
  canvas.getContext('2d')?.drawImage(r.domElement, 0, 0);
  for (const geo of owned) geo.dispose();
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  const material = new THREE.MeshBasicMaterial({ map: texture, alphaTest: 0.4, side: THREE.DoubleSide, color: 0xf2f2f2 });
  const depth = new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, map: texture, alphaTest: 0.4 });
  const pic = { canvas, texture, material, depth };
  pictures.set(key, pic);
  if (pictures.size > 300) {
    // Only drop from cache without disposing immediately in case a live scene mesh still binds the texture.
    const first = pictures.keys().next().value!;
    pictures.delete(first);
  }
  return pic;
}

const tmpA = new THREE.Vector3();
const tmpB = new THREE.Vector3();
const tmpQ = new THREE.Quaternion();
const tmpE = new THREE.Euler();

/**
 * A plant image quad `width` × `height` standing on its base. With
 * `facesCamera` it turns about its vertical axis toward whatever camera
 * renders it (and toward the sun for its shadow).
 */
export function plantImageMesh(pic: { material: THREE.Material; depth: THREE.Material }, width: number, height: number, facesCamera: boolean, reverse: boolean): THREE.Mesh {
  const geo = new THREE.PlaneGeometry(width, height);
  geo.translate(0, height / 2, 0);
  const mesh = new THREE.Mesh(geo, pic.material);
  mesh.customDepthMaterial = pic.depth;
  if (reverse) mesh.scale.x = -1;
  if (facesCamera) {
    mesh.onBeforeRender = (_r, _s, camera) => {
      const parent = mesh.parent;
      if (!parent) return;
      mesh.getWorldPosition(tmpA);
      camera.getWorldPosition(tmpB);
      const yaw = Math.atan2(tmpB.x - tmpA.x, tmpB.z - tmpA.z);
      parent.getWorldQuaternion(tmpQ);
      tmpE.setFromQuaternion(tmpQ, 'YXZ');
      mesh.rotation.y = yaw - tmpE.y;
      mesh.updateMatrix();
      mesh.matrixWorld.multiplyMatrices(parent.matrixWorld, mesh.matrix);
    };
  }
  return mesh;
}
