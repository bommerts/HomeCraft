// Post-processing for the rasterised 3D view: ambient occlusion (GTAO),
// depth of field, bloom and the Watercolor and Duotone looks, composed with
// three's EffectComposer:
//   RenderPass -> GTAOPass -> BokehPass -> UnrealBloomPass -> OutputPass (tone mapping, sRGB) -> Watercolor -> Duotone
// Built lazily; only used while one of the effects is on.

import * as THREE from 'three';
import { BokehPass } from 'three/examples/jsm/postprocessing/BokehPass.js';
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js';
import { GTAOPass } from 'three/examples/jsm/postprocessing/GTAOPass.js';
import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js';
import { RenderPass } from 'three/examples/jsm/postprocessing/RenderPass.js';
import { ShaderPass } from 'three/examples/jsm/postprocessing/ShaderPass.js';
import { UnrealBloomPass } from 'three/examples/jsm/postprocessing/UnrealBloomPass.js';
import { WatercolorShader } from './watercolor';

export interface EffectOptions {
  ao: boolean;
  aoIntensity: number;
  bloom: boolean;
  bloomStrength: number;
  watercolor: boolean;
  watercolorEdges: number;
  watercolorGrain: number;
  watercolorBleed: number;
  duotone: boolean;
  duoLight: string;
  duoDark: string;
  duoDesaturation: number;
  duoTone: number;
  /** Depth of field: focus distance (inches) and f-stop. */
  dof: boolean;
  focus: number;
  fStop: number;
  /** Device pixels per CSS pixel of the target (effect sizes scale with it). */
  pixelScale: number;
}

/** Duotone (Chief Architect): desaturate, then map luminance onto a Dark → Light ramp. */
export const DuotoneShader = {
  name: 'DuotoneShader',
  uniforms: {
    tDiffuse: { value: null },
    light: { value: new THREE.Color('#fff1d6') },
    dark: { value: new THREE.Color('#3a2a1c') },
    desaturation: { value: 1 },
    tone: { value: 0.6 },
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
    uniform vec3 light;
    uniform vec3 dark;
    uniform float desaturation;
    uniform float tone;
    varying vec2 vUv;
    void main() {
      vec3 c = texture2D( tDiffuse, vUv ).rgb;
      float l = dot( c, vec3( 0.299, 0.587, 0.114 ) );
      vec3 g = mix( c, vec3( l ), desaturation );
      vec3 duo = mix( dark, light, smoothstep( 0.0, 1.0, l ) );
      gl_FragColor = vec4( mix( g, duo, tone ), 1.0 );
    }
  `,
};

export class PostFX {
  private composer: EffectComposer | null = null;
  private renderPass: RenderPass | null = null;
  private gtao: GTAOPass | null = null;
  private bokeh: BokehPass | null = null;
  private bloom: UnrealBloomPass | null = null;
  private output: OutputPass | null = null;
  private watercolor: ShaderPass | null = null;
  private duotone: ShaderPass | null = null;
  private camera: THREE.Camera | null = null;
  private size = new THREE.Vector2();

  constructor(
    private renderer: THREE.WebGLRenderer,
    private scene: THREE.Scene,
  ) {}

  static needed(o: Pick<EffectOptions, 'ao' | 'bloom' | 'watercolor' | 'duotone' | 'dof'>): boolean {
    return o.ao || o.bloom || o.watercolor || o.duotone || o.dof;
  }

  private build(camera: THREE.Camera, w: number, h: number): void {
    this.dispose();
    const composer = new EffectComposer(this.renderer);
    composer.setPixelRatio(1);
    composer.setSize(w, h);
    this.renderPass = new RenderPass(this.scene, camera);
    composer.addPass(this.renderPass);
    this.gtao = new GTAOPass(this.scene, camera, w, h);
    // Scene units are inches: sample about two feet around each point.
    this.gtao.updateGtaoMaterial({ radius: 22, distanceExponent: 1.5, thickness: 8, scale: 1, samples: 16, distanceFallOff: 1, screenSpaceRadius: false });
    this.gtao.updatePdMaterial({ lumaPhi: 10, depthPhi: 2, normalPhi: 3, radius: 6, radiusExponent: 1, rings: 2, samples: 16 });
    composer.addPass(this.gtao);
    const persp = camera as THREE.PerspectiveCamera;
    if (persp.isPerspectiveCamera) {
      this.bokeh = new BokehPass(this.scene, persp, { focus: 500, aperture: 0.0001, maxblur: 0.012 });
      composer.addPass(this.bokeh);
    }
    this.bloom = new UnrealBloomPass(new THREE.Vector2(w, h), 0.35, 0.55, 0.95);
    composer.addPass(this.bloom);
    this.output = new OutputPass();
    composer.addPass(this.output);
    this.watercolor = new ShaderPass(WatercolorShader);
    composer.addPass(this.watercolor);
    this.duotone = new ShaderPass(DuotoneShader);
    composer.addPass(this.duotone);
    this.composer = composer;
    this.camera = camera;
    this.size.set(w, h);
  }

  render(camera: THREE.Camera, o: EffectOptions): void {
    const buf = this.renderer.getDrawingBufferSize(new THREE.Vector2());
    const w = Math.max(1, buf.x);
    const h = Math.max(1, buf.y);
    // GTAO compiles perspective/orthographic variants: rebuild when the camera object changes.
    if (!this.composer || this.camera !== camera) this.build(camera, w, h);
    const composer = this.composer!;
    if (this.size.x !== w || this.size.y !== h) {
      composer.setSize(w, h);
      this.size.set(w, h);
    }
    this.gtao!.enabled = o.ao;
    this.gtao!.blendIntensity = o.aoIntensity;
    if (this.bokeh) {
      this.bokeh.enabled = o.dof;
      const u = this.bokeh.uniforms as Record<string, { value: number }>;
      u.focus.value = o.focus;
      // Inches: about 1% of the image blur 20 ft from the focus at f/4.
      u.aperture.value = 0.00045 / Math.max(0.5, o.fStop);
      u.maxblur.value = 0.014;
      u.aspect.value = w / h;
    }
    this.bloom!.enabled = o.bloom;
    this.bloom!.strength = o.bloomStrength;
    const wc = this.watercolor!;
    wc.enabled = o.watercolor;
    wc.uniforms.resolution.value.set(w, h);
    wc.uniforms.edgeStrength.value = o.watercolorEdges;
    wc.uniforms.grain.value = o.watercolorGrain;
    wc.uniforms.bleed.value = o.watercolorBleed;
    wc.uniforms.pixelScale.value = o.pixelScale;
    const duo = this.duotone!;
    duo.enabled = o.duotone;
    (duo.uniforms.light.value as THREE.Color).set(o.duoLight).convertLinearToSRGB();
    (duo.uniforms.dark.value as THREE.Color).set(o.duoDark).convertLinearToSRGB();
    duo.uniforms.desaturation.value = o.duoDesaturation;
    duo.uniforms.tone.value = o.duoTone;
    composer.render();
  }

  dispose(): void {
    if (!this.composer) return;
    this.gtao?.dispose();
    this.bokeh?.dispose();
    this.bloom?.dispose();
    this.output?.dispose();
    this.watercolor?.dispose();
    this.duotone?.dispose();
    this.composer.dispose();
    this.gtao = null;
    this.bloom = null;
    this.output = null;
    this.watercolor = null;
    this.duotone = null;
    this.composer = null;
    this.bokeh = null;
    this.camera = null;
  }
}
