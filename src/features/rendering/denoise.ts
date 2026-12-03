// Denoising and display of the ray traced image:
//   1. firefly removal: a pixel much brighter than all of its neighbours is
//      pulled down to them (stray light paths that hit a small bright bulb);
//   2. an edge-aware à-trous wavelet filter (Dammertz et al. 2010), guided
//      by a normal + depth buffer rendered by the rasteriser, so it smooths
//      noise inside surfaces without blurring across edges and corners. Its
//      strength falls as samples accumulate;
//   3. the "present" pass: exposure, tone mapping, colour adjustment (Hue,
//      Saturation, Brightness) and the output colour space.

import * as THREE from 'three';
import { FullScreenQuad } from 'three/examples/jsm/postprocessing/Pass.js';

const VERT = 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4( position.xy, 0.0, 1.0 ); }';

/** View-space normal (xyz) and distance (w) of the visible surfaces. */
const gbufferMaterial = new THREE.ShaderMaterial({
  vertexShader: /* glsl */ `
    #include <common>
    varying vec3 vN;
    varying float vZ;
    void main() {
      #include <beginnormal_vertex>
      #include <defaultnormal_vertex>
      vN = normalize( transformedNormal );
      #include <begin_vertex>
      #include <project_vertex>
      vZ = -mvPosition.z;
    }`,
  fragmentShader: /* glsl */ `
    varying vec3 vN;
    varying float vZ;
    void main() {
      vec3 n = normalize( vN ) * ( gl_FrontFacing ? 1.0 : -1.0 );
      gl_FragColor = vec4( n, vZ );
    }`,
  side: THREE.DoubleSide,
});

const FIREFLY = new THREE.ShaderMaterial({
  uniforms: { map: { value: null }, texel: { value: new THREE.Vector2() } },
  vertexShader: VERT,
  fragmentShader: /* glsl */ `
    uniform sampler2D map;
    uniform vec2 texel;
    varying vec2 vUv;
    float lum( vec3 c ) { return dot( c, vec3( 0.2126, 0.7152, 0.0722 ) ); }
    void main() {
      vec4 c = texture2D( map, vUv );
      float l = lum( c.rgb );
      float mx = 0.0;
      vec3 avg = vec3( 0.0 );
      for ( int y = -1; y <= 1; y ++ ) {
        for ( int x = -1; x <= 1; x ++ ) {
          if ( x == 0 && y == 0 ) continue;
          vec3 s = texture2D( map, vUv + vec2( float( x ), float( y ) ) * texel ).rgb;
          mx = max( mx, lum( s ) );
          avg += s;
        }
      }
      avg /= 8.0;
      // Much brighter than every neighbour: an isolated firefly.
      if ( l > 2.5 * mx + 0.02 ) c.rgb = avg + ( c.rgb - avg ) * ( ( 2.5 * mx + 0.02 ) / max( l, 1e-5 ) ) * 0.25;
      gl_FragColor = c;
    }`,
  depthTest: false,
  depthWrite: false,
});

const ATROUS = new THREE.ShaderMaterial({
  uniforms: {
    map: { value: null },
    gbuf: { value: null },
    texel: { value: new THREE.Vector2() },
    stepSize: { value: 1 },
    phiColor: { value: 1 },
    phiNormal: { value: 64 },
    phiDepth: { value: 0.03 },
  },
  vertexShader: VERT,
  fragmentShader: /* glsl */ `
    uniform sampler2D map;
    uniform sampler2D gbuf;
    uniform vec2 texel;
    uniform float stepSize;
    uniform float phiColor;
    uniform float phiNormal;
    uniform float phiDepth;
    varying vec2 vUv;
    float lum( vec3 c ) { return dot( c, vec3( 0.2126, 0.7152, 0.0722 ) ); }
    void main() {
      vec4 c0 = texture2D( map, vUv );
      vec4 g0 = texture2D( gbuf, vUv );
      // Sky / background (no surface): leave as it is.
      if ( g0.w <= 0.0 || g0.w > 1e6 ) { gl_FragColor = c0; return; }
      float l0 = lum( c0.rgb );
      float k[3];
      k[0] = 3.0 / 8.0; k[1] = 1.0 / 4.0; k[2] = 1.0 / 16.0;
      vec3 sum = vec3( 0.0 );
      float wsum = 0.0;
      for ( int y = -2; y <= 2; y ++ ) {
        for ( int x = -2; x <= 2; x ++ ) {
          vec2 uv = vUv + vec2( float( x ), float( y ) ) * texel * stepSize;
          vec4 c = texture2D( map, uv );
          vec4 g = texture2D( gbuf, uv );
          if ( g.w <= 0.0 || g.w > 1e6 ) continue;
          float h = k[ x < 0 ? -x : x ] * k[ y < 0 ? -y : y ];
          float dl = lum( c.rgb ) - l0;
          float wc = exp( -( dl * dl ) / ( phiColor * ( l0 * l0 + 0.002 ) + 1e-6 ) );
          float wn = pow( max( dot( g.xyz, g0.xyz ), 0.0 ), phiNormal );
          float wz = exp( -abs( g.w - g0.w ) / ( phiDepth * g0.w * stepSize + 1e-3 ) );
          float w = h * wc * wn * wz;
          sum += c.rgb * w;
          wsum += w;
        }
      }
      gl_FragColor = vec4( wsum > 0.0 ? sum / wsum : c0.rgb, c0.a );
    }`,
  depthTest: false,
  depthWrite: false,
});

/** Final display: exposure and tone mapping (renderer settings), colour adjustment, output colour space. */
const PRESENT = new THREE.ShaderMaterial({
  uniforms: { map: { value: null }, hue: { value: 0 }, saturation: { value: 1 }, brightness: { value: 1 } },
  vertexShader: VERT,
  fragmentShader: /* glsl */ `
    uniform sampler2D map;
    uniform float hue;
    uniform float saturation;
    uniform float brightness;
    varying vec2 vUv;
    vec3 hueRotate( vec3 c, float a ) {
      // Rotation about the grey axis.
      const vec3 k = vec3( 0.57735 );
      float ca = cos( a );
      return c * ca + cross( k, c ) * sin( a ) + k * dot( k, c ) * ( 1.0 - ca );
    }
    void main() {
      vec3 c = max( texture2D( map, vUv ).rgb, vec3( 0.0 ) ) * brightness;
      if ( hue != 0.0 ) c = max( hueRotate( c, hue ), vec3( 0.0 ) );
      float l = dot( c, vec3( 0.2126, 0.7152, 0.0722 ) );
      c = max( mix( vec3( l ), c, saturation ), vec3( 0.0 ) );
      gl_FragColor = vec4( c, 1.0 );
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
    }`,
  depthTest: false,
  depthWrite: false,
  toneMapped: true,
});

export interface DenoiseOptions {
  denoise: boolean;
  samples: number;
  hue: number;
  saturation: number;
  brightness: number;
}

export class TraceDenoiser {
  private gbuf: THREE.WebGLRenderTarget | null = null;
  private a: THREE.WebGLRenderTarget | null = null;
  private b: THREE.WebGLRenderTarget | null = null;
  private quad = new FullScreenQuad();
  private gbufSig = '';

  private ensure(w: number, h: number): void {
    const make = (): THREE.WebGLRenderTarget => new THREE.WebGLRenderTarget(w, h, { type: THREE.HalfFloatType, depthBuffer: false, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter });
    if (!this.a || this.a.width !== w || this.a.height !== h) {
      this.a?.dispose();
      this.b?.dispose();
      this.a = make();
      this.b = make();
    }
    if (!this.gbuf || this.gbuf.width !== w || this.gbuf.height !== h) {
      this.gbuf?.dispose();
      this.gbuf = new THREE.WebGLRenderTarget(w, h, { type: THREE.FloatType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter });
      this.gbufSig = '';
    }
  }

  /** Render the normal/depth guide for the camera (again only when the view or the model changed). */
  updateGuide(renderer: THREE.WebGLRenderer, scene: THREE.Scene, camera: THREE.Camera, w: number, h: number, sceneKey: string): void {
    this.ensure(w, h);
    const e = camera.matrixWorld.elements;
    const p = (camera as THREE.PerspectiveCamera).projectionMatrix.elements;
    const sig = `${sceneKey}|${w}x${h}|${Array.from(e, (x) => x.toFixed(3)).join(',')}|${Array.from(p, (x) => x.toFixed(5)).join(',')}`;
    if (sig === this.gbufSig) return;
    this.gbufSig = sig;
    const prevTarget = renderer.getRenderTarget();
    const prevOverride = scene.overrideMaterial;
    const prevBg = scene.background;
    const prevFog = scene.fog;
    const clear = renderer.getClearColor(new THREE.Color());
    const clearA = renderer.getClearAlpha();
    const auto = renderer.autoClear;
    const shadows = renderer.shadowMap.autoUpdate;
    const hidden: THREE.Object3D[] = [];
    for (const c of scene.children) {
      if (c.visible && (c.userData?.isSky || c.userData?.techniqueOverlay)) {
        c.visible = false;
        hidden.push(c);
      }
    }
    try {
      scene.overrideMaterial = gbufferMaterial;
      scene.background = null;
      scene.fog = null;
      renderer.shadowMap.autoUpdate = false;
      renderer.setRenderTarget(this.gbuf);
      renderer.setClearColor(0x000000, 0);
      renderer.autoClear = true;
      renderer.clear();
      renderer.render(scene, camera);
    } finally {
      for (const c of hidden) c.visible = true;
      scene.overrideMaterial = prevOverride;
      scene.background = prevBg;
      scene.fog = prevFog;
      renderer.shadowMap.autoUpdate = shadows;
      renderer.setClearColor(clear, clearA);
      renderer.autoClear = auto;
      renderer.setRenderTarget(prevTarget);
    }
  }

  invalidateGuide(): void {
    this.gbufSig = '';
  }

  /** Denoise `src` (linear HDR) and draw it to the current target (the canvas) with tone mapping. */
  present(renderer: THREE.WebGLRenderer, src: THREE.Texture, w: number, h: number, o: DenoiseOptions): void {
    let tex: THREE.Texture = src;
    const prevTarget = renderer.getRenderTarget();
    if (o.denoise && this.gbuf && o.samples >= 1) {
      this.ensure(w, h);
      const texel = new THREE.Vector2(1 / w, 1 / h);
      const tm = renderer.toneMapping;
      renderer.toneMapping = THREE.NoToneMapping;
      try {
        // 1. fireflies
        FIREFLY.uniforms.map.value = tex;
        FIREFLY.uniforms.texel.value.copy(texel);
        this.quad.material = FIREFLY;
        renderer.setRenderTarget(this.a);
        this.quad.render(renderer);
        tex = this.a!.texture;
        // 2. à-trous: fewer and gentler passes as the image converges.
        const s = o.samples;
        const passes = s < 8 ? 5 : s < 32 ? 4 : s < 128 ? 3 : s < 400 ? 2 : 1;
        const phi = Math.max(0.04, 2.2 / Math.sqrt(Math.max(1, s)));
        let read = this.a!;
        let write = this.b!;
        for (let i = 0; i < passes; i++) {
          ATROUS.uniforms.map.value = read.texture;
          ATROUS.uniforms.gbuf.value = this.gbuf.texture;
          ATROUS.uniforms.texel.value.copy(texel);
          ATROUS.uniforms.stepSize.value = 1 << i;
          ATROUS.uniforms.phiColor.value = phi / (1 << i);
          this.quad.material = ATROUS;
          renderer.setRenderTarget(write);
          this.quad.render(renderer);
          const t = read;
          read = write;
          write = t;
        }
        tex = read.texture;
      } finally {
        renderer.toneMapping = tm;
        renderer.setRenderTarget(prevTarget);
      }
    }
    PRESENT.uniforms.map.value = tex;
    PRESENT.uniforms.hue.value = (o.hue * Math.PI) / 180;
    PRESENT.uniforms.saturation.value = o.saturation;
    PRESENT.uniforms.brightness.value = o.brightness;
    this.quad.material = PRESENT;
    this.quad.render(renderer);
  }

  dispose(): void {
    this.gbuf?.dispose();
    this.a?.dispose();
    this.b?.dispose();
    this.gbuf = this.a = this.b = null;
  }
}
