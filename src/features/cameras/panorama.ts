// 360° panorama export: render a cube map from the current camera position
// (WebGLCubeRenderTarget + CubeCamera), then unwrap it into a 2:1
// equirectangular image with a shader (same mapping as math.ts's
// equirectToDirection), applying the renderer's exposure and tone mapping so
// it matches the 3D view, and save it as a PNG.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { panoramaSize, yawOfDirection } from './math';

const VERTEX = /* glsl */ `
varying vec2 vUv;
void main() {
  vUv = uv;
  gl_Position = vec4(position.xy, 0.0, 1.0);
}
`;

const FRAGMENT = /* glsl */ `
uniform samplerCube tCube;
uniform float uYaw;
uniform float uExposure;
uniform int uToneMap;
varying vec2 vUv;
const float PI = 3.141592653589793;

vec3 RRTAndODTFit(vec3 v) {
  vec3 a = v * (v + 0.0245786) - 0.000090537;
  vec3 b = v * (0.983729 * v + 0.4329510) + 0.238081;
  return a / b;
}

vec3 acesFilmic(vec3 color) {
  const mat3 ACESInputMat = mat3(
    vec3(0.59719, 0.07600, 0.02840),
    vec3(0.35458, 0.90834, 0.13383),
    vec3(0.04823, 0.01566, 0.83777)
  );
  const mat3 ACESOutputMat = mat3(
    vec3( 1.60475, -0.10208, -0.00327),
    vec3(-0.53108,  1.10813, -0.07276),
    vec3(-0.07367, -0.00605,  1.07602)
  );
  color *= uExposure / 0.6;
  color = ACESInputMat * color;
  color = RRTAndODTFit(color);
  color = ACESOutputMat * color;
  return clamp(color, 0.0, 1.0);
}

vec3 toSRGB(vec3 c) {
  c = clamp(c, 0.0, 1.0);
  return mix(c * 12.92, pow(c, vec3(1.0 / 2.4)) * 1.055 - 0.055, step(0.0031308, c));
}

void main() {
  // vUv.y = 1 at the top of the image.
  float lon = (vUv.x - 0.5) * 2.0 * PI + uYaw;
  float lat = (vUv.y - 0.5) * PI;
  vec3 dir = vec3(cos(lat) * sin(lon), sin(lat), -cos(lat) * cos(lon));
  vec3 c = textureCube(tCube, dir).rgb;
  if (uToneMap == 1) c = acesFilmic(c);
  else c = clamp(c * uExposure, 0.0, 1.0);
  gl_FragColor = vec4(toSRGB(c), 1.0);
}
`;

export const PANORAMA_SIZES = [
  { value: '2048', label: '2048 × 1024 (preview)' },
  { value: '4096', label: '4096 × 2048 (recommended)' },
  { value: '8192', label: '8192 × 4096 (maximum)' },
];

/** The largest panorama width this GPU can make. */
export function maxPanoramaWidth(renderer: THREE.WebGLRenderer): number {
  const caps = renderer.capabilities;
  return Math.min(caps.maxTextureSize, caps.maxCubemapSize * 4);
}

/**
 * Render a 360° equirectangular panorama from `position`, centred on the
 * heading `yaw` (see math.ts). Returns a PNG blob.
 */
export async function renderPanorama(app: App, position: THREE.Vector3, yaw: number, width: number): Promise<Blob> {
  const v = app.view3d;
  const r = v.renderer;
  const size = panoramaSize(Math.min(width, maxPanoramaWidth(r)));
  v.ensureBuilt();
  const cubeTarget = new THREE.WebGLCubeRenderTarget(size.face, { type: THREE.HalfFloatType, generateMipmaps: false, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter });
  const cubeCam = new THREE.CubeCamera(2, 60000, cubeTarget);
  cubeCam.position.copy(position);
  const target = new THREE.WebGLRenderTarget(size.width, size.height, { type: THREE.UnsignedByteType, depthBuffer: false, generateMipmaps: false });
  const material = new THREE.ShaderMaterial({
    uniforms: {
      tCube: { value: cubeTarget.texture },
      uYaw: { value: yaw },
      uExposure: { value: r.toneMappingExposure },
      uToneMap: { value: r.toneMapping === THREE.ACESFilmicToneMapping ? 1 : 0 },
    },
    vertexShader: VERTEX,
    fragmentShader: FRAGMENT,
    depthTest: false,
    depthWrite: false,
  });
  const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), material);
  quad.frustumCulled = false;
  const quadScene = new THREE.Scene();
  quadScene.add(quad);
  const quadCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);

  // Hide on-screen decorations (selection outlines) and section clipping.
  const scene = v.scene;
  const hidden: THREE.Object3D[] = [];
  for (const c of scene.children) {
    if (c.name === 'selection-highlight' && c.visible) {
      c.visible = false;
      hidden.push(c);
    }
  }
  const clips = r.clippingPlanes;
  const prevTarget = r.getRenderTarget();
  try {
    r.clippingPlanes = [];
    cubeCam.update(r, scene);
    r.setRenderTarget(target);
    r.render(quadScene, quadCam);
    // Read back in bands (row 0 is the bottom of the image) into a canvas.
    const canvas = document.createElement('canvas');
    canvas.width = size.width;
    canvas.height = size.height;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('No 2D canvas available');
    const band = 128;
    const buf = new Uint8Array(size.width * band * 4);
    for (let y0 = 0; y0 < size.height; y0 += band) {
      const rows = Math.min(band, size.height - y0);
      r.readRenderTargetPixels(target, 0, y0, size.width, rows, buf);
      const img = ctx.createImageData(size.width, rows);
      const rowBytes = size.width * 4;
      for (let k = 0; k < rows; k++) img.data.set(buf.subarray(k * rowBytes, (k + 1) * rowBytes), (rows - 1 - k) * rowBytes);
      ctx.putImageData(img, 0, size.height - y0 - rows);
      // Let the UI breathe on very large panoramas.
      if (size.width >= 8192 && (y0 / band) % 8 === 7) await new Promise((res) => setTimeout(res, 0));
    }
    return await new Promise<Blob>((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('Could not encode the panorama'))), 'image/png'));
  } finally {
    r.setRenderTarget(prevTarget);
    r.clippingPlanes = clips;
    for (const o of hidden) o.visible = true;
    cubeTarget.dispose();
    target.dispose();
    material.dispose();
    quad.geometry.dispose();
  }
}

/** Where a panorama is taken from: the current perspective camera (eye position and heading). */
export function panoramaOrigin(app: App): { position: THREE.Vector3; yaw: number } | null {
  const v = app.view3d;
  if (v.orthoCamera) return null;
  const pc = v.perspCamera;
  const dir = new THREE.Vector3();
  pc.getWorldDirection(dir);
  return { position: pc.position.clone(), yaw: yawOfDirection({ x: dir.x, y: 0, z: dir.z }) };
}
