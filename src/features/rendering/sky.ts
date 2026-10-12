// The generated sky: three.js's Preetham Sky shader (examples/jsm/objects/
// Sky.js) driven by the sun, extended with a brightness gain, a deep-blue
// night sky with stars, and a switch to leave out the sun disc (used when the
// sky is rendered into an environment map for ray tracing, where the sun is a
// separate light). The dome follows the camera so it is always "at infinity".

import * as THREE from 'three';
import { Sky } from 'three/examples/jsm/objects/Sky.js';

const NIGHT_GLSL = /* glsl */ `
float rndStar( vec3 p ) {
	p = fract( p * vec3( 0.1031, 0.1030, 0.0973 ) );
	p += dot( p, p.yxz + 33.33 );
	return fract( ( p.x + p.y ) * p.z );
}
vec3 nightSky( vec3 direction ) {
	float h = max( direction.y, 0.0 );
	vec3 col = mix( vec3( 0.012, 0.016, 0.034 ), vec3( 0.0025, 0.0035, 0.009 ), pow( h, 0.6 ) );
	vec3 sp = direction * 260.0;
	vec3 cell = floor( sp );
	float r = rndStar( cell );
	if ( r > 0.9965 && direction.y > 0.02 ) {
		vec3 f = fract( sp ) - 0.5;
		float star = smoothstep( 0.22, 0.0, length( f ) );
		float twinkle = 0.45 + 0.55 * rndStar( cell + 17.0 );
		col += vec3( 0.9, 0.95, 1.0 ) * star * twinkle * 1.6 * smoothstep( 0.02, 0.2, direction.y );
	}
	return col;
}
`;

/** A Sky mesh whose material has `skyGain`, `sunDisk` and `nightAmount` uniforms. */
export function createSkyMesh(): THREE.Mesh<THREE.BoxGeometry, THREE.ShaderMaterial> {
  const sky = new Sky() as unknown as THREE.Mesh<THREE.BoxGeometry, THREE.ShaderMaterial>;
  const mat = sky.material;
  mat.uniforms.skyGain = { value: 0.55 };
  mat.uniforms.sunDisk = { value: 1 };
  mat.uniforms.nightAmount = { value: 0 };
  let fs = mat.fragmentShader;
  const disc = 'L0 += ( vSunE * 19000.0 * Fex ) * sundisk;';
  const out = 'gl_FragColor = vec4( texColor, 1.0 );';
  if (fs.includes(disc) && fs.includes(out)) {
    fs = fs.replace('void main() {', `uniform float skyGain;\nuniform float sunDisk;\nuniform float nightAmount;\n${NIGHT_GLSL}\nvoid main() {`);
    fs = fs.replace(disc, 'L0 += ( vSunE * 19000.0 * Fex ) * sundisk * sunDisk;');
    fs = fs.replace(out, 'texColor = texColor * skyGain + nightAmount * nightSky( direction );\n\t\t\tgl_FragColor = vec4( texColor, 1.0 );');
    mat.fragmentShader = fs;
  } else {
    console.warn('Sky shader changed upstream: night sky and gain are disabled.');
  }
  mat.uniforms.mieCoefficient.value = 0.005;
  mat.uniforms.mieDirectionalG.value = 0.8;
  mat.uniforms.turbidity.value = 2.5;
  mat.uniforms.rayleigh.value = 1.2;
  mat.uniforms.cloudScale.value = 0.00025;
  mat.uniforms.cloudSpeed.value = 0;
  sky.name = 'generated-sky';
  sky.frustumCulled = false;
  sky.renderOrder = -1000;
  sky.userData.isSky = true;
  return sky;
}

export interface SkyParams {
  /** Unit vector toward the sun (world). */
  sunDir: THREE.Vector3;
  /** Sun elevation in degrees. */
  elevation: number;
  /** Cloud cover 0..1. */
  clouds: number;
}

/** Set a sky material's uniforms for a sun position. */
export function updateSkyUniforms(mat: THREE.ShaderMaterial, p: SkyParams): void {
  const u = mat.uniforms;
  u.sunPosition.value.copy(p.sunDir);
  // Hazier air near the horizon makes for warmer sunsets.
  const low = Math.max(0, Math.min(1, (20 - p.elevation) / 20));
  u.turbidity.value = 2.2 + 2.2 * low;
  u.rayleigh.value = 1.1 + 1.4 * low;
  u.mieDirectionalG.value = 0.8 + 0.06 * low;
  // The low-sun sky is much dimmer in the model than to the eye: lift it a little.
  u.skyGain.value = 0.55 + 0.35 * low;
  u.cloudCoverage.value = p.clouds;
  u.cloudDensity.value = 0.25 + 0.5 * p.clouds;
  u.nightAmount.value = 1 - Math.max(0, Math.min(1, (p.elevation + 8) / 7));
}

/** The sky dome in the 3D view. */
export class SkyDome {
  readonly mesh = createSkyMesh();
  private envScene: THREE.Scene | null = null;
  private envSky: THREE.Mesh<THREE.BoxGeometry, THREE.ShaderMaterial> | null = null;

  get material(): THREE.ShaderMaterial {
    return this.mesh.material;
  }

  update(p: SkyParams): void {
    updateSkyUniforms(this.mesh.material, p);
  }

  /** Keep the dome centred on the camera and inside its far plane. */
  follow(camera: THREE.Camera): void {
    const far = (camera as THREE.PerspectiveCamera).far ?? 50000;
    this.mesh.position.copy(camera.position);
    this.mesh.scale.setScalar(Math.max(10, far * 0.95));
    this.mesh.updateMatrixWorld(true);
  }

  /**
   * Render the sky into a cube map (linear HDR), with or without the sun
   * disc. The caller owns (and disposes) the target.
   */
  renderCube(renderer: THREE.WebGLRenderer, size = 256, withSun = false): THREE.WebGLCubeRenderTarget {
    if (!this.envScene) {
      this.envScene = new THREE.Scene();
      this.envSky = createSkyMesh();
      this.envSky.scale.setScalar(5000);
      this.envScene.add(this.envSky);
    }
    const src = this.mesh.material.uniforms;
    const dst = this.envSky!.material.uniforms;
    for (const k of Object.keys(src)) {
      const v = src[k].value;
      if (v && typeof v.copy === 'function') dst[k].value.copy(v);
      else dst[k].value = v;
    }
    dst.sunDisk.value = withSun ? 1 : 0;
    const target = new THREE.WebGLCubeRenderTarget(size, { type: THREE.HalfFloatType, generateMipmaps: false });
    const cam = new THREE.CubeCamera(1, 20000, target);
    const prevTarget = renderer.getRenderTarget();
    cam.update(renderer, this.envScene);
    renderer.setRenderTarget(prevTarget);
    return target;
  }

  dispose(): void {
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
    this.envSky?.geometry.dispose();
    this.envSky?.material.dispose();
  }
}
