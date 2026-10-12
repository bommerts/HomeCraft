// Watercolor post-process (display-space image in, painted image out),
// after Bousseau et al. 2006 / Montesdeoca et al. 2017:
//   - abstraction: fine texture detail is washed out (a wide disc average
//     replaces the image where it is locally flat, edges are kept)
//   - colour bleed: the lookup wobbles with low-frequency noise so washes
//     run a little past their edges
//   - pigment density, C' = C - (C - C²)(d - 1), where d grows with
//     turbulence (pooling), edge darkening (pigment collecting at the rim of
//     each wash), granulation (pigment settling in the paper's dips, more in
//     dark washes) and paper grain
//   - paper: fibres and grain, and unpainted paper showing through the
//     lightest washes

import * as THREE from 'three';

export const WatercolorShader = {
  name: 'WatercolorShader',
  uniforms: {
    tDiffuse: { value: null },
    resolution: { value: new THREE.Vector2(1, 1) },
    edgeStrength: { value: 1 },
    grain: { value: 1 },
    bleed: { value: 1 },
    /** Pixel scale (device pixel ratio / capture scale) so the effect has the same size on any target. */
    pixelScale: { value: 1 },
  },
  vertexShader: /* glsl */ `
    varying vec2 vUv;
    void main() {
      vUv = uv;
      gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
    }
  `,
  fragmentShader: /* glsl */ `
    uniform sampler2D tDiffuse;
    uniform vec2 resolution;
    uniform float edgeStrength;
    uniform float grain;
    uniform float bleed;
    uniform float pixelScale;
    varying vec2 vUv;

    float hash( vec2 p ) {
      vec3 p3 = fract( vec3( p.xyx ) * 0.1031 );
      p3 += dot( p3, p3.yzx + 33.33 );
      return fract( ( p3.x + p3.y ) * p3.z );
    }
    float vnoise( vec2 p ) {
      vec2 i = floor( p );
      vec2 f = fract( p );
      f = f * f * ( 3.0 - 2.0 * f );
      return mix( mix( hash( i ), hash( i + vec2( 1.0, 0.0 ) ), f.x ), mix( hash( i + vec2( 0.0, 1.0 ) ), hash( i + vec2( 1.0, 1.0 ) ), f.x ), f.y );
    }
    float fbm( vec2 p ) {
      float v = 0.0;
      float a = 0.5;
      for ( int i = 0; i < 4; i ++ ) {
        v += a * vnoise( p );
        p = p * 2.03 + 17.1;
        a *= 0.5;
      }
      return v;
    }
    float luma( vec3 c ) {
      return dot( c, vec3( 0.299, 0.587, 0.114 ) );
    }
    vec3 tap( vec2 uv ) {
      return texture2D( tDiffuse, clamp( uv, vec2( 0.0005 ), vec2( 0.9995 ) ) ).rgb;
    }

    void main() {
      vec2 px = 1.0 / resolution;
      vec2 frag = vUv * resolution / pixelScale;

      // Colour bleed: wobble the lookup with low-frequency noise.
      vec2 wob = vec2( fbm( frag / 60.0 + 3.1 ), fbm( frag / 60.0 + 8.7 ) ) - 0.5;
      vec2 uv = vUv + wob * px * pixelScale * 8.0 * bleed;

      // Abstraction: a small and a wide disc average. Where the two agree the
      // area is flat (texture detail): take the wide wash. Edges keep the small one.
      vec3 c0 = tap( uv );
      vec3 small = c0 * 0.2;
      vec3 wide = vec3( 0.0 );
      float rs = 1.5 * pixelScale;
      float rw = ( 3.5 + 2.5 * bleed ) * pixelScale;
      for ( int i = 0; i < 8; i ++ ) {
        float a = float( i ) * 0.785398 + 0.3;
        vec2 d = vec2( cos( a ), sin( a ) );
        small += tap( uv + d * rs * px ) * 0.1;
        wide += tap( uv + d * rw * px ) * 0.08 + tap( uv + d * rw * 0.5 * px ) * 0.045;
      }
      float edge = clamp( length( small - wide ) * 4.0, 0.0, 1.0 );
      vec3 c = mix( wide, small, smoothstep( 0.15, 0.6, edge ) );

      // Edge darkening: pigment collects at the rim of a wash (where it meets a lighter one).
      float rim = clamp( ( luma( wide ) - luma( small ) ) * 6.0, 0.0, 1.0 ) + edge * 0.35;

      // Turbulence (pooling), granulation and paper grain.
      float turb = fbm( frag / 90.0 ) - 0.5;
      float gran = vnoise( frag / 2.2 ) * 0.6 + vnoise( frag / 6.0 ) * 0.4 - 0.5;
      float paper = vnoise( frag / 1.6 ) * 0.5 + vnoise( frag / 4.0 ) * 0.5 - 0.5;
      float fibre = vnoise( vec2( frag.x / 2.0, frag.y / 26.0 ) + fbm( frag / 40.0 ) * 6.0 ) - 0.5;
      float dark = 1.0 - luma( c );

      float density = 1.0 + turb * 0.7 + rim * 0.75 * edgeStrength + gran * 0.45 * grain * ( 0.3 + dark ) + paper * 0.2 * grain;
      vec3 col = c - ( c - c * c ) * ( density - 1.0 );

      // Wash toward paper: lift and soften the colour, warm paper white.
      vec3 paperWhite = vec3( 0.985, 0.97, 0.94 );
      col = mix( col, vec3( luma( col ) ), 0.12 );
      col = mix( col, paperWhite, 0.1 );
      col *= 1.0 + fibre * 0.04 * grain;
      // Unpainted paper shows through the lightest washes.
      col = mix( col, paperWhite, smoothstep( 0.86, 1.0, luma( c ) ) * 0.7 );

      gl_FragColor = vec4( clamp( col, 0.0, 1.0 ), 1.0 );
    }
  `,
};
