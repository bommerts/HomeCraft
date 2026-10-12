// Exposure and tone mapping for the 3D views:
//   - Hable ("Uncharted 2") filmic tone mapping, Chief Architect's choice for
//     interiors, installed as three.js's CustomToneMapping;
//   - Automatic Exposure for Physically Based views: the log-average
//     luminance of the accumulated image, measured on the GPU on a small
//     grid, sets the exposure so the scene's middle tones sit at a middle
//     grey (the window no longer decides how dark the room is).

import * as THREE from 'three';
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js';
import type { ToneMappingId } from './settings';

const HABLE = /* glsl */ `
vec3 hableCurve( vec3 x ) {
	const float A = 0.15;
	const float B = 0.50;
	const float C = 0.10;
	const float D = 0.20;
	const float E = 0.02;
	const float F = 0.30;
	return ( ( x * ( A * x + C * B ) + D * E ) / ( x * ( A * x + B ) + D * F ) ) - E / F;
}
// Hable / Uncharted 2 filmic curve (white point 11.2): softer, less saturated highlights.
vec3 CustomToneMapping( vec3 color ) {
	color *= toneMappingExposure * 2.0;
	vec3 white = hableCurve( vec3( 11.2 ) );
	return saturate( hableCurve( color ) / white );
}`;

let installed = false;

/** Install the Hable operator as CustomToneMapping (once, before any program compiles with it). */
export function installHable(): void {
  if (installed) return;
  installed = true;
  const chunk = THREE.ShaderChunk.tonemapping_pars_fragment;
  const stub = 'vec3 CustomToneMapping( vec3 color ) { return color; }';
  if (chunk.includes(stub)) THREE.ShaderChunk.tonemapping_pars_fragment = chunk.replace(stub, HABLE);
  else console.warn('Tone mapping chunk changed upstream: Hable tone mapping falls back to ACES.');
}

export function hableAvailable(): boolean {
  return THREE.ShaderChunk.tonemapping_pars_fragment.includes('hableCurve');
}

installHable();

export const TONE: Record<ToneMappingId, THREE.ToneMapping> = {
  hable: THREE.CustomToneMapping,
  aces: THREE.ACESFilmicToneMapping,
  agx: THREE.AgXToneMapping,
  neutral: THREE.NeutralToneMapping,
};

export function toneMappingFor(id: ToneMappingId): THREE.ToneMapping {
  if (id === 'hable' && !hableAvailable()) return THREE.ACESFilmicToneMapping;
  return TONE[id];
}

/** Middle grey the automatic exposure aims the scene's log-average luminance at. */
export const EXPOSURE_KEY = 0.2;

/**
 * Exposure for a log-average luminance (pure, for tests): key / Lavg,
 * clamped. Very dark scenes are not pushed all the way to middle grey (a
 * night view should still look like night).
 */
export function exposureFor(logAvg: number, key = EXPOSURE_KEY): number {
  const lavg = Math.exp(logAvg);
  if (!Number.isFinite(lavg) || lavg <= 0) return 1;
  // Below ~0.02 the scene is dim: lift it, but less than fully.
  const k = lavg < 0.02 ? key * Math.pow(lavg / 0.02, 0.25) : key;
  return Math.min(24, Math.max(0.05, k / lavg));
}

/** Log-average luminance of samples (rgb triples), ignoring the brightest 2% (light fixtures, the sun's glint). */
export function logAverage(rgb: ArrayLike<number>, stride = 4): number {
  const lums: number[] = [];
  for (let i = 0; i + 2 < rgb.length; i += stride) {
    const l = 0.2126 * rgb[i] + 0.7152 * rgb[i + 1] + 0.0722 * rgb[i + 2];
    if (Number.isFinite(l)) lums.push(Math.max(l, 1e-5));
  }
  if (!lums.length) return 0;
  lums.sort((a, b) => a - b);
  const n = Math.max(1, Math.floor(lums.length * 0.98));
  let s = 0;
  for (let i = 0; i < n; i++) s += Math.log(lums[i]);
  return s / n;
}

const GRID = 32;

/** Measures the luminance of an HDR texture on the GPU (a GRID×GRID box-filtered downsample). */
export class ExposureMeter {
  private target = new THREE.WebGLRenderTarget(GRID, GRID, { type: THREE.FloatType, depthBuffer: false, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter });
  private quad = new FullScreenQuad(
    new THREE.ShaderMaterial({
      uniforms: { map: { value: null }, texel: { value: new THREE.Vector2(1, 1) } },
      vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4( position.xy, 0.0, 1.0 ); }',
      fragmentShader: /* glsl */ `
        uniform sampler2D map;
        uniform vec2 texel;
        varying vec2 vUv;
        void main() {
          // 4x4 taps spread over this cell of the image.
          vec3 sum = vec3( 0.0 );
          for ( int y = 0; y < 4; y ++ ) {
            for ( int x = 0; x < 4; x ++ ) {
              vec2 o = ( vec2( float( x ), float( y ) ) - 1.5 ) / 4.0 * texel;
              sum += max( texture2D( map, vUv + o ).rgb, vec3( 0.0 ) );
            }
          }
          gl_FragColor = vec4( sum / 16.0, 1.0 );
        }`,
      depthTest: false,
      depthWrite: false,
    }),
  );
  private pixels = new Float32Array(GRID * GRID * 4);

  /** Log-average luminance of `tex`, or null if it could not be read. */
  measure(renderer: THREE.WebGLRenderer, tex: THREE.Texture): number | null {
    const m = this.quad.material as THREE.ShaderMaterial;
    m.uniforms.map.value = tex;
    m.uniforms.texel.value.set(1 / GRID, 1 / GRID);
    const prev = renderer.getRenderTarget();
    const tm = renderer.toneMapping;
    try {
      renderer.toneMapping = THREE.NoToneMapping;
      renderer.setRenderTarget(this.target);
      this.quad.render(renderer);
      renderer.readRenderTargetPixels(this.target, 0, 0, GRID, GRID, this.pixels);
    } catch {
      return null;
    } finally {
      renderer.setRenderTarget(prev);
      renderer.toneMapping = tm;
    }
    return logAverage(this.pixels);
  }

  dispose(): void {
    this.target.dispose();
    this.quad.dispose();
    (this.quad.material as THREE.Material).dispose();
  }
}
