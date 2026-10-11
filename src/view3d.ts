// The 3D view: builds meshes from the plan, with an orbit camera and a
// first-person walkthrough mode. World units are inches; world X = plan x,
// world Z = plan y, Y is up.

import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { PointerLockControls } from 'three/examples/jsm/controls/PointerLockControls.js';
import { Vec2, add, dot, labelPoint, perp, scale, sub } from './geometry';
import { Opening, PlanStore, Wall, wallDir, wallLength } from './model';

const EYE_HEIGHT = 64;
const PLAYER_RADIUS = 10;
const WALK_SPEED = 66; // inches per second (~3.75 mph)
const RUN_SPEED = 150;

/** A solid stretch of wall, used for walkthrough collision. */
interface Blocker {
  a: Vec2;
  u: Vec2;
  n: Vec2;
  s0: number;
  s1: number;
  h: number;
}

export class View3D {
  readonly renderer: THREE.WebGLRenderer;
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(55, 1, 2, 60000);
  private orbit: OrbitControls;
  private look: PointerLockControls;
  private house = new THREE.Group();
  private ceilings = new THREE.Group();
  private sun: THREE.DirectionalLight;
  private indoor = new THREE.AmbientLight('#fff8ee', 0);
  private builtRevision = -1;
  private blockers: Blocker[] = [];
  private keys = new Set<string>();
  private clock = new THREE.Clock();
  private mats = makeMaterials();
  private bounds = new THREE.Box3();
  private hasFramed = false;

  mode: 'orbit' | 'walk' = 'orbit';
  /** Called with the walker's plan position and heading while walking. */
  onWalkerMove: (p: Vec2 | null, heading: number) => void = () => {};
  onLockChange: (locked: boolean) => void = () => {};

  constructor(
    private host: HTMLElement,
    private store: PlanStore,
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.05;
    host.appendChild(this.renderer.domElement);

    this.scene.background = new THREE.Color('#bcd8ee');
    this.scene.fog = new THREE.Fog('#bcd8ee', 6000, 30000);

    const hemi = new THREE.HemisphereLight('#eaf4ff', '#a39d8a', 1.5);
    this.scene.add(hemi);
    // Extra fill light while walking, standing in for interior lighting.
    this.indoor.intensity = 0;
    this.scene.add(this.indoor);
    this.sun = new THREE.DirectionalLight('#fff3e0', 2.2);
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.bias = -0.0005;
    this.sun.shadow.normalBias = 0.5;
    this.scene.add(this.sun, this.sun.target);

    const ground = new THREE.Mesh(new THREE.CircleGeometry(25000, 64), this.mats.ground);
    ground.rotation.x = -Math.PI / 2;
    ground.position.y = -0.6;
    ground.receiveShadow = true;
    this.scene.add(ground);

    this.scene.add(this.house);
    this.ceilings.visible = false;
    this.scene.add(this.ceilings);

    this.camera.position.set(-300, 700, 1100);
    this.orbit = new OrbitControls(this.camera, this.renderer.domElement);
    this.orbit.enableDamping = true;
    this.orbit.maxPolarAngle = Math.PI / 2 - 0.03;
    this.orbit.minDistance = 60;
    this.orbit.maxDistance = 15000;
    this.orbit.screenSpacePanning = false;

    this.look = new PointerLockControls(this.camera, this.renderer.domElement);
    this.look.addEventListener('lock', () => this.onLockChange(true));
    this.look.addEventListener('unlock', () => {
      this.keys.clear();
      this.onLockChange(false);
    });
    this.renderer.domElement.addEventListener('click', () => {
      if (this.mode === 'walk' && !this.look.isLocked) this.look.lock();
    });

    window.addEventListener('keydown', (e) => {
      if (this.mode === 'walk' && this.look.isLocked) this.keys.add(e.code);
    });
    window.addEventListener('keyup', (e) => this.keys.delete(e.code));
    window.addEventListener('blur', () => this.keys.clear());

    new ResizeObserver(() => this.resize()).observe(host);
    this.resize();
    this.renderer.setAnimationLoop(() => this.frame());
  }

  // ---------------------------------------------------------------- modes

  startWalk(): void {
    this.rebuildIfNeeded();
    this.mode = 'walk';
    this.orbit.enabled = false;
    this.ceilings.visible = true;
    this.indoor.intensity = 0.9;
    // Start in the middle of the largest room, facing its longest direction.
    const rooms = [...this.store.rooms].sort((a, b) => b.area - a.area);
    if (rooms.length) {
      const p = labelPoint(rooms[0].inner);
      this.camera.position.set(p.x, EYE_HEIGHT, p.y);
    } else {
      const c = this.bounds.isEmpty() ? new THREE.Vector3() : this.bounds.getCenter(new THREE.Vector3());
      const size = this.bounds.isEmpty() ? new THREE.Vector3(240, 0, 240) : this.bounds.getSize(new THREE.Vector3());
      this.camera.position.set(c.x, EYE_HEIGHT, c.z + size.z / 2 + 240);
    }
    this.camera.rotation.set(0, 0, 0, 'YXZ');
    this.camera.lookAt(this.camera.position.x + 1, EYE_HEIGHT, this.camera.position.z);
    this.reportWalker();
  }

  lockPointer(): void {
    if (this.mode === 'walk') this.look.lock();
  }

  stopWalk(): void {
    if (this.mode !== 'walk') return;
    this.mode = 'orbit';
    if (this.look.isLocked) this.look.unlock();
    this.ceilings.visible = false;
    this.indoor.intensity = 0;
    this.orbit.enabled = true;
    this.onWalkerMove(null, 0);
    this.frameHouse();
  }

  /** Point the orbit camera at the whole house. */
  frameHouse(): void {
    this.rebuildIfNeeded();
    if (this.bounds.isEmpty()) {
      this.orbit.target.set(0, 0, 0);
      this.camera.position.set(-300, 700, 1100);
      this.orbit.update();
      return;
    }
    const c = this.bounds.getCenter(new THREE.Vector3());
    const size = this.bounds.getSize(new THREE.Vector3());
    const r = Math.max(size.x, size.z, 240);
    this.orbit.target.set(c.x, 30, c.z);
    this.camera.position.set(c.x - r * 0.55, r * 0.75, c.z + r * 1.05);
    this.camera.lookAt(this.orbit.target);
    this.orbit.update();
  }

  // ---------------------------------------------------------------- loop

  private resize(): void {
    const w = this.host.clientWidth;
    const h = this.host.clientHeight;
    if (w === 0 || h === 0) return;
    this.renderer.setSize(w, h);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
  }

  private frame(): void {
    const dt = Math.min(this.clock.getDelta(), 0.1);
    if (this.host.clientWidth === 0) return; // hidden in plan-only layout
    this.rebuildIfNeeded();
    if (this.mode === 'walk') this.walkStep(dt);
    else this.orbit.update();
    this.renderer.render(this.scene, this.camera);
  }

  private walkStep(dt: number): void {
    if (!this.look.isLocked) return;
    const k = this.keys;
    const f = (k.has('KeyW') || k.has('ArrowUp') ? 1 : 0) - (k.has('KeyS') || k.has('ArrowDown') ? 1 : 0);
    const r = (k.has('KeyD') || k.has('ArrowRight') ? 1 : 0) - (k.has('KeyA') || k.has('ArrowLeft') ? 1 : 0);
    if (f === 0 && r === 0) return;
    const speed = k.has('ShiftLeft') || k.has('ShiftRight') ? RUN_SPEED : WALK_SPEED;
    const fwd = new THREE.Vector3();
    this.camera.getWorldDirection(fwd);
    fwd.y = 0;
    fwd.normalize();
    const right = new THREE.Vector3(-fwd.z, 0, fwd.x);
    const move = fwd.multiplyScalar(f).add(right.multiplyScalar(r)).normalize().multiplyScalar(speed * dt);
    // Move each axis separately so walls slide rather than stop you dead.
    const pos = this.camera.position;
    if (!this.blocked(pos.x + move.x, pos.z)) pos.x += move.x;
    if (!this.blocked(pos.x, pos.z + move.z)) pos.z += move.z;
    pos.y = EYE_HEIGHT;
    this.reportWalker();
  }

  private reportWalker(): void {
    const dir = new THREE.Vector3();
    this.camera.getWorldDirection(dir);
    this.onWalkerMove({ x: this.camera.position.x, y: this.camera.position.z }, Math.atan2(dir.z, dir.x));
  }

  private blocked(x: number, z: number): boolean {
    const p = { x, y: z };
    for (const b of this.blockers) {
      const rel = sub(p, b.a);
      const s = dot(rel, b.u);
      const t = dot(rel, b.n);
      if (Math.abs(t) < b.h + PLAYER_RADIUS && s > b.s0 - PLAYER_RADIUS && s < b.s1 + PLAYER_RADIUS) return true;
    }
    return false;
  }

  // ---------------------------------------------------------------- building

  private rebuildIfNeeded(): void {
    if (this.builtRevision === this.store.revision) return;
    this.builtRevision = this.store.revision;
    const wasEmpty = this.bounds.isEmpty();
    this.build();
    // Frame the camera the first time there is something to look at.
    if ((!this.hasFramed || wasEmpty) && !this.bounds.isEmpty() && this.mode === 'orbit') {
      this.hasFramed = true;
      this.frameHouse();
    }
  }

  private build(): void {
    disposeGroup(this.house);
    disposeGroup(this.ceilings);
    this.blockers = [];
    const m = this.mats;

    for (const w of this.store.data.walls) this.buildWall(w);

    for (const room of this.store.rooms) {
      // Centerline outline, so the floor continues under door openings.
      const floorShape = new THREE.Shape(room.center.map((p) => new THREE.Vector2(p.x, -p.y)));
      const floor = new THREE.Mesh(new THREE.ShapeGeometry(floorShape), m.floor);
      floor.rotation.x = -Math.PI / 2;
      floor.position.y = 0.05;
      floor.receiveShadow = true;
      setPlanarUV(floor.geometry, 1 / 96);
      this.house.add(floor);

      const height = Math.min(...room.wallIds.map((id) => this.store.wall(id)?.height ?? 96));
      const ceilShape = new THREE.Shape(room.inner.map((p) => new THREE.Vector2(p.x, p.y)));
      const ceil = new THREE.Mesh(new THREE.ShapeGeometry(ceilShape), m.ceiling);
      ceil.rotation.x = Math.PI / 2;
      ceil.position.y = height - 0.05;
      this.ceilings.add(ceil);
    }

    // Aim the sun's shadow camera at the house.
    this.bounds.setFromObject(this.house);
    if (!this.bounds.isEmpty()) {
      const c = this.bounds.getCenter(new THREE.Vector3());
      const s = this.bounds.getSize(new THREE.Vector3());
      const r = Math.max(s.x, s.z);
      this.sun.position.set(c.x + r * 0.5, r * 1.3 + 400, c.z + r * 0.9);
      this.sun.target.position.copy(c);
      const cam = this.sun.shadow.camera;
      const half = r * 0.9 + 200;
      cam.left = -half;
      cam.right = half;
      cam.top = half;
      cam.bottom = -half;
      cam.near = 10;
      cam.far = r * 4 + 2000;
      cam.updateProjectionMatrix();
    }
  }

  private buildWall(w: Wall): void {
    const outline = this.store.outlines.get(w.id);
    if (!outline) return;
    const L = wallLength(w);
    if (L < 1) return;
    const u = wallDir(w);
    const n = perp(u);
    const h = w.thickness / 2;
    const at = (s: number, side: number): Vec2 => add(add(w.a, scale(u, s)), scale(n, side * h));

    const openings = this.store.data.openings
      .filter((o) => o.wallId === w.id)
      .sort((p, q) => p.offset - q.offset);

    // Walk along the wall: full-height stretches between openings,
    // and partial pieces above/below each opening.
    let cursor: number | null = null; // null = still at the mitred start
    const pushSolid = (startS: number | null, endS: number | null): void => {
      const poly: Vec2[] = [];
      if (startS === null) poly.push(outline.aRight, w.a, outline.aLeft);
      else poly.push(at(startS, -1), at(startS, 1));
      if (endS === null) poly.push(outline.bLeft, w.b, outline.bRight);
      else poly.push(at(endS, 1), at(endS, -1));
      this.addPrism(poly, 0, w.height, this.mats.wall);
      const s0 = startS ?? Math.min(dot(sub(outline.aLeft, w.a), u), dot(sub(outline.aRight, w.a), u));
      const s1 = endS ?? Math.max(dot(sub(outline.bLeft, w.a), u), dot(sub(outline.bRight, w.a), u));
      this.blockers.push({ a: w.a, u, n, s0, s1, h });
    };

    for (const o of openings) {
      const s0 = o.offset - o.width / 2;
      const s1 = o.offset + o.width / 2;
      if (cursor === null || s0 > cursor + 0.01) pushSolid(cursor, s0);
      const rect = [at(s0, -1), at(s0, 1), at(s1, 1), at(s1, -1)];
      if (o.sill > 0) this.addPrism(rect, 0, o.sill, this.mats.wall);
      const top = o.sill + o.height;
      if (top < w.height) this.addPrism(rect, top, w.height, this.mats.wall);
      // Windows and low openings still block walking.
      if (o.kind === 'window' || o.sill > 12 || o.height < EYE_HEIGHT + 8) {
        this.blockers.push({ a: w.a, u, n, s0, s1, h });
      }
      this.buildOpeningTrim(w, o, u, n);
      cursor = s1;
    }
    pushSolid(cursor, null);
  }

  private buildOpeningTrim(w: Wall, o: Opening, u: Vec2, n: Vec2): void {
    const m = this.mats;
    const h = w.thickness / 2;
    const s0 = o.offset - o.width / 2;
    const s1 = o.offset + o.width / 2;
    const top = o.sill + o.height;
    const box = (s: number, t: number, len: number, depth: number, y0: number, y1: number, mat: THREE.Material): void => {
      // A box centered at (s, t) in the wall frame, `len` along the wall, `depth` across it.
      const c = add(add(w.a, scale(u, s)), scale(n, t));
      const geo = new THREE.BoxGeometry(len, y1 - y0, depth);
      const mesh = new THREE.Mesh(geo, mat);
      mesh.position.set(c.x, (y0 + y1) / 2, c.y);
      mesh.rotation.y = Math.atan2(-u.y, u.x);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      this.house.add(mesh);
    };
    const jamb = 0.75;
    const depth = w.thickness + 1;
    // Jambs and head line the cut faces of the wall.
    box(s0 + jamb / 2, 0, jamb, depth, o.sill, top, m.trim);
    box(s1 - jamb / 2, 0, jamb, depth, o.sill, top, m.trim);
    box((s0 + s1) / 2, 0, o.width, depth, top - jamb, top, m.trim);

    if (o.kind === 'window') {
      box((s0 + s1) / 2, 0, o.width, depth + 2, o.sill, o.sill + 1, m.trim); // sill board
      const fw = 2; // frame width
      const ft = 2; // frame thickness
      box((s0 + s1) / 2, 0, o.width - 2 * jamb, ft, o.sill + 1, o.sill + 1 + fw, m.frame);
      box((s0 + s1) / 2, 0, o.width - 2 * jamb, ft, top - jamb - fw, top - jamb, m.frame);
      box(s0 + jamb + fw / 2, 0, fw, ft, o.sill + 1, top - jamb, m.frame);
      box(s1 - jamb - fw / 2, 0, fw, ft, o.sill + 1, top - jamb, m.frame);
      if (o.width >= 48) box((s0 + s1) / 2, 0, fw, ft, o.sill + 1, top - jamb, m.frame);
      const glass = new THREE.Mesh(new THREE.BoxGeometry(o.width - 2 * jamb, o.height - jamb - 1, 0.25), m.glass);
      const c = add(w.a, scale(u, (s0 + s1) / 2));
      glass.position.set(c.x, o.sill + 1 + (o.height - jamb - 1) / 2, c.y);
      glass.rotation.y = Math.atan2(-u.y, u.x);
      this.house.add(glass);
    } else {
      // Door leaf, open 90 degrees, hinged at one jamb and swung to one side.
      const side = o.swingRight ? -1 : 1;
      const hingeS = o.hingeAtB ? s1 - jamb : s0 + jamb;
      const leafW = o.width - 2 * jamb;
      const leafT = 1.75;
      const inward = o.hingeAtB ? -1 : 1;
      const hinge = add(add(w.a, scale(u, hingeS + (inward * leafT) / 2)), scale(n, side * h));
      const center = add(hinge, scale(n, (side * leafW) / 2));
      const leaf = new THREE.Mesh(new THREE.BoxGeometry(leafW, o.height - jamb - 0.5, leafT), m.door);
      leaf.position.set(center.x, (o.height - jamb) / 2, center.y);
      const dir = scale(n, side);
      leaf.rotation.y = Math.atan2(-dir.y, dir.x);
      leaf.castShadow = true;
      leaf.receiveShadow = true;
      this.house.add(leaf);
      // Knob
      const knobPos = add(hinge, scale(n, side * (leafW - 3)));
      for (const off of [-1, 1]) {
        const k = new THREE.Mesh(new THREE.SphereGeometry(1.1, 12, 8), m.metal);
        const p = add(knobPos, scale(u, off * inward * 1.6));
        k.position.set(p.x, 36, p.y);
        this.house.add(k);
      }
    }
  }

  /** Extrude a plan polygon vertically from y0 to y1. */
  private addPrism(poly: Vec2[], y0: number, y1: number, mat: THREE.Material): void {
    if (y1 - y0 < 0.01) return;
    const shape = new THREE.Shape(poly.map((p) => new THREE.Vector2(p.x, -p.y)));
    const geo = new THREE.ExtrudeGeometry(shape, { depth: y1 - y0, bevelEnabled: false });
    geo.rotateX(-Math.PI / 2);
    geo.translate(0, y0, 0);
    const mesh = new THREE.Mesh(geo, mat);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    this.house.add(mesh);
  }
}

// ---------------------------------------------------------------- helpers

function disposeGroup(g: THREE.Group): void {
  for (const child of [...g.children]) {
    g.remove(child);
    if (child instanceof THREE.Mesh) child.geometry.dispose();
  }
}

/** Give a horizontal mesh UVs from its plan position so floor textures tile in world units. */
function setPlanarUV(geo: THREE.BufferGeometry, perInch: number): void {
  const pos = geo.getAttribute('position');
  const uv = new Float32Array(pos.count * 2);
  for (let i = 0; i < pos.count; i++) {
    uv[i * 2] = pos.getX(i) * perInch;
    uv[i * 2 + 1] = pos.getY(i) * perInch;
  }
  geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
}

function makeMaterials() {
  return {
    wall: new THREE.MeshStandardMaterial({ color: '#efe9de', roughness: 0.92 }),
    trim: new THREE.MeshStandardMaterial({ color: '#fbfaf6', roughness: 0.6 }),
    frame: new THREE.MeshStandardMaterial({ color: '#f4f4f2', roughness: 0.5 }),
    door: new THREE.MeshStandardMaterial({ color: '#9b7650', roughness: 0.7 }),
    metal: new THREE.MeshStandardMaterial({ color: '#b8b2a6', roughness: 0.3, metalness: 0.9 }),
    glass: new THREE.MeshStandardMaterial({
      color: '#bfe3f5',
      roughness: 0.05,
      metalness: 0.1,
      transparent: true,
      opacity: 0.28,
      depthWrite: false,
    }),
    floor: new THREE.MeshStandardMaterial({ map: woodTexture(), roughness: 0.75 }),
    ceiling: new THREE.MeshStandardMaterial({ color: '#fbfbf8', emissive: '#4a4945', roughness: 1, side: THREE.DoubleSide }),
    ground: new THREE.MeshStandardMaterial({ color: '#7d9a5a', roughness: 1 }),
  };
}

/** Procedural plank texture; one texture tile covers 96" x 96". */
function woodTexture(): THREE.Texture {
  const c = document.createElement('canvas');
  c.width = 512;
  c.height = 512;
  const g = c.getContext('2d')!;
  const planks = 16; // 6" planks
  const ph = c.height / planks;
  let seed = 7;
  const rnd = (): number => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  for (let i = 0; i < planks; i++) {
    const base = 150 + rnd() * 30;
    const offset = rnd() * c.width;
    for (const shift of [0, c.width / 2 + rnd() * 120]) {
      const x = (offset + shift) % c.width;
      g.fillStyle = `rgb(${base + 40}, ${base}, ${base - 55})`;
      g.fillRect(x - c.width, i * ph, c.width, ph);
      g.fillRect(x, i * ph, c.width, ph);
    }
    // Grain streaks
    for (let s = 0; s < 18; s++) {
      g.strokeStyle = `rgba(90, 60, 30, ${0.05 + rnd() * 0.08})`;
      g.lineWidth = 1;
      const y = i * ph + rnd() * ph;
      g.beginPath();
      g.moveTo(0, y);
      g.bezierCurveTo(c.width * 0.3, y + rnd() * 4 - 2, c.width * 0.6, y + rnd() * 4 - 2, c.width, y);
      g.stroke();
    }
    g.fillStyle = 'rgba(60, 40, 20, 0.45)';
    g.fillRect(0, i * ph, c.width, 1);
    // Plank end joints
    const jx = rnd() * c.width;
    g.fillRect(jx, i * ph, 1, ph);
  }
  const tex = new THREE.CanvasTexture(c);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 8;
  return tex;
}
