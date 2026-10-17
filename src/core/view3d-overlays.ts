// Chief Architect touches for the 3D view (UI-REFERENCE §7.2):
// - the floating coordinate axes at the lower left (X red, Y green, Z blue,
//   in Chief's axes: Z up, Y north = up the plan, i.e. world -Z here);
// - the selection's bounding-box outline in the Selection Line colour
//   (drawn together with the edge outlines of the selected meshes).

import * as THREE from 'three';

/** Screen size of the axes gizmo in CSS pixels (Chief: 40 px axes). */
const GIZMO_PX = 76;

function label(text: string, color: string): THREE.Sprite {
  const c = document.createElement('canvas');
  c.width = c.height = 64;
  const g = c.getContext('2d')!;
  g.font = '600 40px "Segoe UI", system-ui, sans-serif';
  g.textAlign = 'center';
  g.textBaseline = 'middle';
  g.lineWidth = 6;
  g.strokeStyle = 'rgba(255,255,255,0.85)';
  g.strokeText(text, 32, 34);
  g.fillStyle = color;
  g.fillText(text, 32, 34);
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  const s = new THREE.Sprite(new THREE.SpriteMaterial({ map: tex, depthTest: false, transparent: true, toneMapped: false }));
  s.scale.set(0.42, 0.42, 1);
  return s;
}

export class AxesGizmo {
  private scene = new THREE.Scene();
  private cam = new THREE.OrthographicCamera(-1.35, 1.35, 1.35, -1.35, 0.1, 10);
  visible = true;

  constructor() {
    const axes: [THREE.Vector3, string, string][] = [
      [new THREE.Vector3(1, 0, 0), '#e03c31', 'X'],
      [new THREE.Vector3(0, 0, -1), '#2e9d3a', 'Y'],
      [new THREE.Vector3(0, 1, 0), '#2f6fe0', 'Z'],
    ];
    for (const [dir, color, name] of axes) {
      const geo = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(), dir.clone().multiplyScalar(0.8)]);
      const line = new THREE.Line(geo, new THREE.LineBasicMaterial({ color, depthTest: false, toneMapped: false }));
      this.scene.add(line);
      const head = new THREE.Mesh(new THREE.ConeGeometry(0.07, 0.2, 12), new THREE.MeshBasicMaterial({ color, depthTest: false, toneMapped: false }));
      head.position.copy(dir.clone().multiplyScalar(0.85));
      head.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
      this.scene.add(head);
      const l = label(name, color);
      l.position.copy(dir.clone().multiplyScalar(1.12));
      this.scene.add(l);
    }
  }

  /** Draw the gizmo over the lower-left corner of what `renderer` just rendered with `camera`. */
  render(renderer: THREE.WebGLRenderer, camera: THREE.Camera): void {
    if (!this.visible) return;
    const size = renderer.getSize(new THREE.Vector2());
    if (size.x < GIZMO_PX * 2 || size.y < GIZMO_PX * 2) return;
    const dir = new THREE.Vector3();
    camera.getWorldDirection(dir);
    this.cam.position.copy(dir).multiplyScalar(-3);
    this.cam.quaternion.copy(camera.quaternion);
    this.cam.updateMatrixWorld();
    const autoClear = renderer.autoClear;
    const viewport = renderer.getViewport(new THREE.Vector4());
    const scissor = renderer.getScissor(new THREE.Vector4());
    const scissorTest = renderer.getScissorTest();
    try {
      renderer.autoClear = false;
      renderer.setViewport(6, 6, GIZMO_PX, GIZMO_PX);
      renderer.setScissor(6, 6, GIZMO_PX, GIZMO_PX);
      renderer.setScissorTest(true);
      renderer.clearDepth();
      renderer.render(this.scene, this.cam);
    } finally {
      renderer.setViewport(viewport);
      renderer.setScissor(scissor);
      renderer.setScissorTest(scissorTest);
      renderer.autoClear = autoClear;
    }
  }
}

/** The 12 edges of a box as line segments (Chief's 3D selection bounding box). */
export function boxOutline(box: THREE.Box3, material: THREE.LineBasicMaterial): THREE.LineSegments {
  const { min: a, max: b } = box;
  const p = [
    [a.x, a.y, a.z], [b.x, a.y, a.z], [b.x, a.y, a.z], [b.x, a.y, b.z], [b.x, a.y, b.z], [a.x, a.y, b.z], [a.x, a.y, b.z], [a.x, a.y, a.z],
    [a.x, b.y, a.z], [b.x, b.y, a.z], [b.x, b.y, a.z], [b.x, b.y, b.z], [b.x, b.y, b.z], [a.x, b.y, b.z], [a.x, b.y, b.z], [a.x, b.y, a.z],
    [a.x, a.y, a.z], [a.x, b.y, a.z], [b.x, a.y, a.z], [b.x, b.y, a.z], [b.x, a.y, b.z], [b.x, b.y, b.z], [a.x, a.y, b.z], [a.x, b.y, b.z],
  ].flat();
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(p, 3));
  const seg = new THREE.LineSegments(geo, material);
  seg.renderOrder = 11;
  return seg;
}
