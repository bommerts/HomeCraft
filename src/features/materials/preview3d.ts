// The material preview of the Define Material and Plan Materials dialogs
// [M p.1116, p.1120]: the material on a Teapot (Chief's default), Sphere,
// Cube or Plane in a small three.js view of its own, lit by a soft room
// environment so metals and gloss read. Drag to orbit, wheel to zoom;
// Restore Original View resets. The shape is shared by both dialogs and
// remembered (Chief keeps it between sessions).
//
// The preview builds its own three.js material from the definition, so a
// draft can be previewed without registering it (registering would rebuild
// the house on every keystroke).

import * as THREE from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { TeapotGeometry } from 'three/examples/jsm/geometries/TeapotGeometry.js';
import type { App } from '../../core/app';
import type { MaterialDef } from '../../core/registry';
import { textureCanvas } from './generators';

export type PreviewShape = 'teapot' | 'sphere' | 'cube' | 'plane';

const SHAPES: { id: PreviewShape; label: string; icon: string }[] = [
  {
    id: 'teapot',
    label: 'Teapot',
    icon: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 7.5h7.2c0 3-1.4 4.8-3.6 4.8S4 10.5 4 7.5z" fill="currentColor"/><path d="M11 8.4c1.3-.2 2.4-1 2.8-2.3M4.2 8.2C3 8 2 7.2 2 6" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M5.5 7c.4-1.3 1.2-2 2.1-2s1.7.7 2.1 2" fill="none" stroke="currentColor"/><circle cx="7.6" cy="4.2" r=".8" fill="currentColor"/></svg>',
  },
  { id: 'sphere', label: 'Sphere', icon: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="5.6" fill="currentColor"/><ellipse cx="6.2" cy="6" rx="1.8" ry="1.2" fill="#fff" opacity=".55"/></svg>' },
  { id: 'cube', label: 'Cube', icon: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2l5.2 2.6v6.4L8 13.8l-5.2-2.6V4.8z" fill="currentColor"/><path d="M2.8 4.8L8 7.4l5.2-2.6M8 7.4v6.4" fill="none" stroke="#fff" stroke-opacity=".6"/></svg>' },
  { id: 'plane', label: 'Plane', icon: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M1.8 10.6L6.4 5h7.8l-4.6 5.6z" fill="currentColor"/></svg>' },
];

const RESTORE_ICON =
  '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.2 8a4.8 4.8 0 1 0 1.5-3.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M2.6 2.6v3h3" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>';

/** Real-world size (inches) of the preview shape, for texture scale. */
const SHAPE_SIZE = 30;

const PREF = 'materials.previewShape';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function geometryFor(shape: PreviewShape): THREE.BufferGeometry {
  const r = SHAPE_SIZE / 2;
  switch (shape) {
    case 'sphere':
      return new THREE.SphereGeometry(r, 64, 48);
    case 'cube':
      return new THREE.BoxGeometry(SHAPE_SIZE * 0.8, SHAPE_SIZE * 0.8, SHAPE_SIZE * 0.8);
    case 'plane': {
      const g = new THREE.PlaneGeometry(SHAPE_SIZE * 1.4, SHAPE_SIZE * 1.4);
      g.rotateX(-Math.PI / 2);
      return g;
    }
    default: {
      // Scale the teapot to SHAPE_SIZE across (spout to handle), centred.
      const g = new TeapotGeometry(10, 12);
      g.computeBoundingBox();
      const bb = g.boundingBox!;
      const k = (SHAPE_SIZE * 1.1) / Math.max(bb.max.x - bb.min.x, 1e-6);
      g.translate(-(bb.min.x + bb.max.x) / 2, -(bb.min.y + bb.max.y) / 2, -(bb.min.z + bb.max.z) / 2);
      g.scale(k, k, k);
      g.computeBoundingBox();
      return g;
    }
  }
}

/** Texture repeat for a shape: its UVs run 0..1 across about SHAPE_SIZE inches (twice round a sphere). */
function uvSpan(shape: PreviewShape): [number, number] {
  if (shape === 'sphere') return [Math.PI * SHAPE_SIZE, (Math.PI * SHAPE_SIZE) / 2];
  if (shape === 'plane') return [SHAPE_SIZE * 1.4, SHAPE_SIZE * 1.4];
  if (shape === 'cube') return [SHAPE_SIZE * 0.8, SHAPE_SIZE * 0.8];
  return [SHAPE_SIZE * 1.6, SHAPE_SIZE];
}

export class MaterialPreview {
  readonly element = h('div', 'mat-prev');
  private readonly canvas = h('canvas', 'mat-prev-canvas');
  private readonly caption = h('div', 'mat-prev-caption muted');
  private renderer: THREE.WebGLRenderer | null = null;
  private readonly scene = new THREE.Scene();
  private readonly camera = new THREE.PerspectiveCamera(30, 1, 1, 1000);
  private readonly pivot = new THREE.Group();
  private mesh: THREE.Mesh | null = null;
  private material: THREE.Material | null = null;
  private def: MaterialDef | null = null;
  private shape: PreviewShape;
  private yaw = -0.5;
  private pitch = 0.42;
  private dist = 105;
  private shapeButtons = new Map<PreviewShape, HTMLButtonElement>();
  private timer = 0;
  private disposed = false;

  constructor(
    private readonly app: App,
    private readonly assetUrl: (textureId: string) => string | null,
  ) {
    const saved = app.prefs.get(PREF);
    this.shape = SHAPES.some((s) => s.id === saved) ? (saved as PreviewShape) : 'teapot';
    const bar = h('div', 'mat-prev-bar');
    bar.setAttribute('role', 'toolbar');
    bar.setAttribute('aria-label', 'Preview shape');
    for (const s of SHAPES) {
      const b = h('button', 'mat-prev-btn');
      b.type = 'button';
      b.title = s.label;
      b.setAttribute('aria-label', s.label);
      b.innerHTML = s.icon;
      b.addEventListener('click', () => this.setShape(s.id));
      this.shapeButtons.set(s.id, b);
      bar.append(b);
    }
    const restore = h('button', 'mat-prev-btn');
    restore.type = 'button';
    restore.title = 'Restore Original View';
    restore.setAttribute('aria-label', 'Restore Original View');
    restore.innerHTML = RESTORE_ICON;
    restore.addEventListener('click', () => {
      this.yaw = -0.5;
      this.pitch = 0.42;
      this.dist = 105;
      this.render();
    });
    bar.append(h('span', 'mat-prev-sep'), restore);
    const stage = h('div', 'mat-prev-stage');
    stage.append(this.canvas);
    this.element.append(bar, stage, this.caption);
    this.markShape();
    this.initGL();
    this.bindOrbit();
  }

  private initGL(): void {
    try {
      const r = new THREE.WebGLRenderer({ canvas: this.canvas, antialias: true, preserveDrawingBuffer: true });
      r.outputColorSpace = THREE.SRGBColorSpace;
      r.toneMapping = THREE.ACESFilmicToneMapping;
      r.toneMappingExposure = 1.05;
      this.renderer = r;
      const pm = new THREE.PMREMGenerator(r);
      this.scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
      pm.dispose();
    } catch {
      this.renderer = null;
      this.caption.textContent = '3D preview unavailable';
      return;
    }
    const key = new THREE.DirectionalLight(0xffffff, 1.4);
    key.position.set(-60, 90, 70);
    this.scene.add(key, new THREE.AmbientLight(0xffffff, 0.25), this.pivot);
    // A soft floor disc so shapes sit somewhere.
    const floor = new THREE.Mesh(new THREE.CircleGeometry(2000, 48), new THREE.MeshStandardMaterial({ color: 0xd6d3cc, roughness: 1, envMapIntensity: 0.35 }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.y = -SHAPE_SIZE / 2 - 0.05;
    floor.name = 'floor';
    this.scene.add(floor);
  }

  private bindOrbit(): void {
    let drag: { x: number; y: number; yaw: number; pitch: number } | null = null;
    this.canvas.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      this.canvas.setPointerCapture(e.pointerId);
      drag = { x: e.clientX, y: e.clientY, yaw: this.yaw, pitch: this.pitch };
    });
    this.canvas.addEventListener('pointermove', (e) => {
      if (!drag) return;
      this.yaw = drag.yaw - (e.clientX - drag.x) * 0.01;
      this.pitch = Math.max(-0.2, Math.min(1.45, drag.pitch + (e.clientY - drag.y) * 0.01));
      this.render();
    });
    const end = (): void => {
      drag = null;
    };
    this.canvas.addEventListener('pointerup', end);
    this.canvas.addEventListener('pointercancel', end);
    this.canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        this.dist = Math.max(55, Math.min(220, this.dist * (e.deltaY > 0 ? 1.1 : 1 / 1.1)));
        this.render();
      },
      { passive: false },
    );
  }

  private markShape(): void {
    for (const [id, b] of this.shapeButtons) {
      b.classList.toggle('on', id === this.shape);
      b.setAttribute('aria-pressed', String(id === this.shape));
    }
  }

  setShape(shape: PreviewShape): void {
    if (shape === this.shape) return;
    this.shape = shape;
    this.app.prefs.set(PREF, shape);
    this.markShape();
    this.rebuild();
  }

  /** Show a material (debounced a little: dialogs call this on every change). */
  show(def: MaterialDef | null, caption?: string): void {
    this.def = def;
    if (caption !== undefined) this.caption.textContent = caption;
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.rebuild(), 60);
  }

  private rebuild(): void {
    if (this.disposed || !this.renderer) return;
    if (this.mesh) {
      this.pivot.remove(this.mesh);
      this.mesh.geometry.dispose();
    }
    this.disposeMaterial();
    if (!this.def) {
      this.mesh = null;
      this.render();
      return;
    }
    this.material = this.makeMaterial(this.def);
    this.mesh = new THREE.Mesh(geometryFor(this.shape), this.material);
    if (this.shape === 'teapot') {
      const bb = this.mesh.geometry.boundingBox!;
      this.mesh.position.y = -SHAPE_SIZE / 2 - bb.min.y;
    } else if (this.shape === 'plane') this.mesh.position.y = -SHAPE_SIZE / 2 + 0.2;
    else if (this.shape === 'cube') this.mesh.position.y = -SHAPE_SIZE / 2 + SHAPE_SIZE * 0.4;
    this.pivot.add(this.mesh);
    this.render();
  }

  private makeMaterial(def: MaterialDef): THREE.Material {
    const params: THREE.MeshPhysicalMaterialParameters = {
      color: new THREE.Color(def.color),
      roughness: def.roughness ?? 0.85,
      metalness: def.metalness ?? 0,
      side: def.doubleSided ? THREE.DoubleSide : THREE.FrontSide,
    };
    if (def.opacity !== undefined && def.opacity < 1) {
      params.transparent = true;
      params.opacity = def.opacity;
      params.depthWrite = false;
    }
    if (def.emissive) {
      params.emissive = new THREE.Color(def.emissive);
      params.emissiveIntensity = def.emissiveIntensity ?? 1;
    }
    const m = new THREE.MeshPhysicalMaterial(params);
    if (def.texture) {
      const tile = def.tile ?? [48, 48];
      const span = uvSpan(this.shape);
      let tex: THREE.Texture | null = null;
      if (def.texture.startsWith('asset:')) {
        const url = this.assetUrl(def.texture.slice(6));
        if (url) {
          const img = new Image();
          tex = new THREE.Texture(img);
          img.onload = () => {
            if (this.material !== m) return;
            tex!.needsUpdate = true;
            this.render();
          };
          img.src = url;
        }
      } else {
        const c = textureCanvas(def.texture, def.textureParams ?? {}, 256);
        if (c) tex = new THREE.CanvasTexture(c);
      }
      if (tex) {
        tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
        tex.colorSpace = THREE.SRGBColorSpace;
        tex.anisotropy = 4;
        tex.repeat.set(span[0] / Math.max(tile[0], 0.01), span[1] / Math.max(tile[1], 0.01));
        if (def.offset) tex.offset.set(def.offset[0] / tile[0], def.offset[1] / tile[1]);
        if (def.angle) tex.rotation = (def.angle * Math.PI) / 180;
        m.map = tex;
        m.color.set(def.tint ?? def.color);
        if (def.bump) {
          m.bumpMap = tex;
          m.bumpScale = def.bump;
        }
      }
    }
    return m;
  }

  private disposeMaterial(): void {
    const m = this.material as THREE.MeshPhysicalMaterial | null;
    if (!m) return;
    m.map?.dispose();
    m.dispose();
    this.material = null;
  }

  /** Draw now (call after the element is in the page and sized). */
  render(): void {
    const r = this.renderer;
    if (!r || this.disposed) return;
    const w = Math.max(1, this.canvas.clientWidth || 260);
    const hh = Math.max(1, this.canvas.clientHeight || 260);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (this.canvas.width !== Math.round(w * dpr) || this.canvas.height !== Math.round(hh * dpr)) {
      r.setPixelRatio(dpr);
      r.setSize(w, hh, false);
    }
    const dark = document.documentElement.dataset.theme === 'dark';
    this.scene.background = new THREE.Color(dark ? 0x3a3a3c : 0xe9e7e2);
    const floor = this.scene.getObjectByName('floor') as THREE.Mesh | undefined;
    if (floor) ((floor.material as THREE.MeshStandardMaterial).color as THREE.Color).set(dark ? 0x58585a : 0xd6d3cc);
    this.camera.aspect = w / hh;
    this.camera.position.set(Math.sin(this.yaw) * Math.cos(this.pitch) * this.dist, Math.sin(this.pitch) * this.dist, Math.cos(this.yaw) * Math.cos(this.pitch) * this.dist);
    this.camera.lookAt(0, -2, 0);
    this.camera.updateProjectionMatrix();
    r.render(this.scene, this.camera);
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    window.clearTimeout(this.timer);
    if (this.mesh) this.mesh.geometry.dispose();
    this.disposeMaterial();
    this.scene.environment?.dispose();
    this.renderer?.dispose();
    this.renderer?.forceContextLoss();
    this.renderer = null;
  }
}
