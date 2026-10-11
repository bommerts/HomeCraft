// Watercolor post-process (display-space image in, painted image out):
//   - colour bleed: the image is sampled through a low-frequency wobble so
//     edges flow a little, and abstracted with a small blur
//   - pigment density (Bousseau et al. 2006): C' = C - (C - C²)(d - 1),
//     where d grows with turbulence (pooling), edge darkening and paper grain
//   - paper: fine grain plus fibres, and a slight lift toward warm paper white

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
      vec2 wob = vec2( fbm( frag / 70.0 + 3.1 ), fbm( frag / 70.0 + 8.7 ) ) - 0.5;
      vec2 uv = vUv + wob * px * pixelScale * 7.0 * bleed;

      // Abstraction: a small blur (smooths fine texture detail like a wet wash).
      float r = 1.6 * pixelScale;
      vec3 c = tap( uv ) * 0.28;
      c += tap( uv + vec2( r, 0.0 ) * px ) * 0.12;
      c += tap( uv - vec2( r, 0.0 ) * px ) * 0.12;
      c += tap( uv + vec2( 0.0, r ) * px ) * 0.12;
      c += tap( uv - vec2( 0.0, r ) * px ) * 0.12;
      c += tap( uv + vec2( r, r ) * px ) * 0.06;
      c += tap( uv - vec2( r, r ) * px ) * 0.06;
      c += tap( uv + vec2( r, -r ) * px ) * 0.06;
      c += tap( uv - vec2( r, -r ) * px ) * 0.06;

      // Edge darkening: pigment collects where the wash changes (Sobel on luminance).
      float e = 1.3 * pixelScale;
      float tl = luma( tap( uv + vec2( -e, e ) * px ) );
      float tc = luma( tap( uv + vec2( 0.0, e ) * px ) );
      float tr = luma( tap( uv + vec2( e, e ) * px ) );
      float ml = luma( tap( uv + vec2( -e, 0.0 ) * px ) );
      float mr = luma( tap( uv + vec2( e, 0.0 ) * px ) );
      float bl = luma( tap( uv + vec2( -e, -e ) * px ) );
      float bc = luma( tap( uv + vec2( 0.0, -e ) * px ) );
      float br = luma( tap( uv + vec2( e, -e ) * px ) );
      float gx = ( tr + 2.0 * mr + br ) - ( tl + 2.0 * ml + bl );
      float gy = ( tl + 2.0 * tc + tr ) - ( bl + 2.0 * bc + br );
      float edge = smoothstep( 0.04, 0.45, sqrt( gx * gx + gy * gy ) );

      // Turbulence (pooling) and paper grain.
      float turb = fbm( frag / 110.0 ) - 0.5;
      float paper = vnoise( frag / 1.7 ) * 0.55 + vnoise( frag / 4.5 ) * 0.45 - 0.5;
      float fibre = vnoise( vec2( frag.x / 2.0, frag.y / 26.0 ) + fbm( frag / 40.0 ) * 6.0 ) - 0.5;

      float density = 1.0 + turb * 0.55 + edge * 0.55 * edgeStrength + paper * 0.32 * grain;
      vec3 col = c - ( c - c * c ) * ( density - 1.0 );

      // Wash toward paper: lift and slightly desaturate, warm paper white.
      vec3 paperWhite = vec3( 0.985, 0.97, 0.94 );
      col = mix( col, vec3( luma( col ) ), 0.1 );
      col = mix( col, paperWhite, 0.07 );
      col *= 1.0 + fibre * 0.035 * grain;
      // Unpainted paper shows through the lightest washes.
      col = mix( col, paperWhite, smoothstep( 0.9, 1.0, luma( c ) ) * 0.6 );

      gl_FragColor = vec4( clamp( col, 0.0, 1.0 ), 1.0 );
    }
  `,
};
