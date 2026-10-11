// Post-processing for the rasterised 3D view: ambient occlusion (GTAO),
// bloom and the watercolor effect, composed with three's EffectComposer:
//   RenderPass -> GTAOPass -> UnrealBloomPass -> OutputPass (tone mapping, sRGB) -> Watercolor
// Built lazily; only used while one of the effects is on.

import * as THREE from 'three';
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
  /** Device pixels per CSS pixel of the target (effect sizes scale with it). */
  pixelScale: number;
}

export class PostFX {
  private composer: EffectComposer | null = null;
  private renderPass: RenderPass | null = null;
  private gtao: GTAOPass | null = null;
  private bloom: UnrealBloomPass | null = null;
  private output: OutputPass | null = null;
  private watercolor: ShaderPass | null = null;
  private camera: THREE.Camera | null = null;
  private size = new THREE.Vector2();

  constructor(
    private renderer: THREE.WebGLRenderer,
    private scene: THREE.Scene,
  ) {}

  static needed(o: Pick<EffectOptions, 'ao' | 'bloom' | 'watercolor'>): boolean {
    return o.ao || o.bloom || o.watercolor;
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
    this.bloom = new UnrealBloomPass(new THREE.Vector2(w, h), 0.35, 0.55, 0.95);
    composer.addPass(this.bloom);
    this.output = new OutputPass();
    composer.addPass(this.output);
    this.watercolor = new ShaderPass(WatercolorShader);
    composer.addPass(this.watercolor);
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
    this.bloom!.enabled = o.bloom;
    this.bloom!.strength = o.bloomStrength;
    const wc = this.watercolor!;
    wc.enabled = o.watercolor;
    wc.uniforms.resolution.value.set(w, h);
    wc.uniforms.edgeStrength.value = o.watercolorEdges;
    wc.uniforms.grain.value = o.watercolorGrain;
    wc.uniforms.bleed.value = o.watercolorBleed;
    wc.uniforms.pixelScale.value = o.pixelScale;
    composer.render();
  }

  dispose(): void {
    this.gtao?.dispose();
    this.bloom?.dispose();
    this.output?.dispose();
    this.watercolor?.dispose();
    this.composer?.dispose();
    this.composer = null;
    this.camera = null;
  }
}
