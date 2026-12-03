// Annotating cross section and elevation views [M p.1177]: Manual
// Dimension, Text and CAD lines drawn in a saved Cross Section/Elevation,
// Back Clipped Cross Section or Wall Elevation view and saved with its
// camera (SavedCamera.notes, undoable). Picking Manual Dimension, Text or
// Draw Line while such a view is in front annotates the view instead of
// bringing the Floor Plan forward; Select Objects picks, drags and deletes
// annotations (entity type 'section-note'; Open Object edits a text).
//
// Notes are built as flat 3D geometry on the camera's cut plane and shown
// only while that camera is rendered — the live view, its thumbnails and
// layout sheets (the camera is recognised by its saved pose) — so they print
// with the view. Coordinates are the view's own: x to the right on screen
// along the cut line, y the absolute height, both in inches.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, type PropSection } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { formatLength } from '../../core/units';
import { isDarkColor, viewColors } from '../../core/view-colors';
import { camerasOf, findCamera, isSectionView, type SectionData } from './data';
import { lineFrame, sectionDirection } from './math';
import type { CameraViews } from './views';

export type NoteKind = 'dim' | 'text' | 'line';

export interface SectionNote {
  id: string;
  kind: NoteKind;
  /** Start (text: its insertion point, the middle of its baseline). */
  a: Vec2;
  /** End of a dimension or line. */
  b?: Vec2;
  text?: string;
}

declare module '../../core/shared' {
  interface SavedCamera {
    /** Annotations drawn in a cross section/elevation view (view coordinates, inches). */
    notes?: SectionNote[];
  }
}

/** Plan tools that annotate a section view when one is in front, and what they draw. */
export const NOTE_TOOLS: Record<string, NoteKind> = {
  'dim-manual': 'dim',
  'dim-end-to-end': 'dim',
  text: 'text',
  callout: 'text',
  label: 'text',
  'cad-line': 'line',
  'cad-polyline': 'line',
};

const NOTE_LABEL: Record<NoteKind, string> = { dim: 'Dimension', text: 'Text', line: 'CAD Line' };

/** Text and dimension label heights in the view (inches; Chief's default text reads about 6" at 1/4" = 1'). */
const TEXT_H = 8;
const DIM_TEXT_H = 6;
const LINE_W = 0.75;
const TICK = 4;
/** Notes sit just behind the cut plane (inside what the cut keeps), drawn over the model. */
const DEPTH = 0.35;

// ---------------------------------------------------------------------------
// Pure geometry

/** The view's frame: where x = 0 is and which way x runs on screen. */
export interface NoteFrame {
  origin: Vec2;
  /** Screen right, in plan. */
  right: Vec2;
  /** View direction, in plan. */
  dir: Vec2;
}

export function noteFrame(sec: SectionData): NoteFrame {
  const dir = sectionDirection(sec.a, sec.b, sec.look);
  // The camera looks along `dir` with Y up: screen right is (-dir.y, dir.x).
  return { origin: { ...sec.a }, right: { x: -dir.y, y: dir.x }, dir };
}

/** View x of a cut-line distance t (from the section's start point). */
export function viewX(sec: SectionData, t: number): number {
  const { u } = lineFrame(sec.a, sec.b);
  const f = noteFrame(sec);
  return t * (u.x * f.right.x + u.y * f.right.y);
}

/** Horizontal or vertical when nearly so (Shift keeps any angle). */
export function lockAxis(a: Vec2, b: Vec2, free: boolean): Vec2 {
  if (free) return b;
  const dx = Math.abs(b.x - a.x);
  const dy = Math.abs(b.y - a.y);
  if (dy <= dx * 0.2) return { x: b.x, y: a.y };
  if (dx <= dy * 0.2) return { x: a.x, y: b.y };
  return b;
}

/** The nearest snap point within `tol`, else `p` on a 1" grid. */
export function snapNote(p: Vec2, targets: Vec2[], tol: number): Vec2 {
  let best: Vec2 | null = null;
  let bd = tol;
  for (const q of targets) {
    const d = Math.hypot(q.x - p.x, q.y - p.y);
    if (d < bd) {
      bd = d;
      best = q;
    }
  }
  return best ? { ...best } : { x: Math.round(p.x), y: Math.round(p.y) };
}

function segDist(p: Vec2, a: Vec2, b: Vec2): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const L2 = dx * dx + dy * dy;
  const t = L2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / L2)) : 0;
  return Math.hypot(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
}

/** Rough width of a text in view inches at a height. */
function textWidth(text: string, h: number): number {
  return Math.max(1, text.length) * h * 0.56;
}

/** How far a view point is from a note (0 inside a text's box). */
export function noteDistance(n: SectionNote, p: Vec2): number {
  if (n.kind === 'text') {
    const w = textWidth(n.text ?? '', TEXT_H);
    const dx = Math.max(0, Math.abs(p.x - n.a.x) - w / 2);
    const dy = Math.max(0, Math.abs(p.y - (n.a.y + TEXT_H / 2)) - TEXT_H / 2);
    return Math.hypot(dx, dy);
  }
  const d = segDist(p, n.a, n.b ?? n.a);
  if (n.kind !== 'dim') return d;
  // The label above the middle of a dimension counts too.
  const m = { x: (n.a.x + (n.b ?? n.a).x) / 2, y: (n.a.y + (n.b ?? n.a).y) / 2 };
  return Math.min(d, Math.max(0, Math.hypot(p.x - m.x, p.y - m.y) - DIM_TEXT_H));
}

/** The text a dimension shows. */
export function dimText(n: Pick<SectionNote, 'a' | 'b'>): string {
  const b = n.b ?? n.a;
  return formatLength(Math.hypot(b.x - n.a.x, b.y - n.a.y));
}

// ---------------------------------------------------------------------------
// 3D geometry

const textCache = new Map<string, THREE.CanvasTexture>();

function textTexture(text: string, color: string, useCache = true): { tex: THREE.CanvasTexture; aspect: number; owned: boolean } {
  const key = `${color}|${text}`;
  let tex = useCache ? textCache.get(key) : undefined;
  const px = 64;
  const font = `${px}px Arial, Helvetica, sans-serif`;
  if (!tex) {
    const c = document.createElement('canvas');
    const g = c.getContext('2d')!;
    g.font = font;
    const w = Math.ceil(g.measureText(text || ' ').width) + 8;
    c.width = w;
    c.height = Math.round(px * 1.25);
    g.font = font;
    g.fillStyle = color;
    g.textBaseline = 'alphabetic';
    g.fillText(text, 4, Math.round(px * 0.95));
    tex = new THREE.CanvasTexture(c);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 4;
    if (useCache) textCache.set(key, tex);
  }
  const img = tex.image as HTMLCanvasElement;
  return { tex, aspect: img.width / img.height, owned: !useCache };
}

class NoteBuilder {
  readonly pos: number[] = [];

  quad(a: Vec2, b: Vec2, w: number): void {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-6) return;
    const nx = (-dy / L) * (w / 2);
    const ny = (dx / L) * (w / 2);
    const p = [
      [a.x + nx, a.y + ny],
      [b.x + nx, b.y + ny],
      [b.x - nx, b.y - ny],
      [a.x - nx, a.y - ny],
    ];
    for (const i of [0, 1, 2, 0, 2, 3]) this.pos.push(p[i][0], p[i][1], 0);
  }
}

function noteMaterial(color: string): THREE.MeshBasicMaterial {
  return new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide, depthTest: false, depthWrite: false, fog: false, toneMapped: false });
}

/** A text label as a textured plane: centred on `at` horizontally, its baseline at `at` (rotated by `angle`). */
function textMesh(text: string, at: Vec2, h: number, angle: number, color: string, useCache = true): THREE.Mesh {
  const { tex, aspect, owned } = textTexture(text, color, useCache);
  const H = h * 1.25;
  const W = H * aspect;
  const geo = new THREE.PlaneGeometry(W, H);
  // Baseline at 0.95/1.25 of the canvas height from its top.
  geo.translate(0, H / 2 - H * (0.95 / 1.25) + 0.0, 0);
  const mat = new THREE.MeshBasicMaterial({ map: tex, transparent: true, side: THREE.DoubleSide, depthTest: false, depthWrite: false, fog: false, toneMapped: false });
  if (owned) mat.userData.ownsMap = true;
  const m = new THREE.Mesh(geo, mat);
  m.position.set(at.x, at.y, 0);
  m.rotation.z = angle;
  m.renderOrder = 21;
  return m;
}

/** Build the notes of a view (in view coordinates; the caller places the group on the cut plane). */
export function buildNotes(notes: SectionNote[], ink: string, selected: Set<string>, selColor: string, useCache = true): THREE.Group {
  const group = new THREE.Group();
  const byColor = new Map<string, NoteBuilder>();
  const lines = (color: string): NoteBuilder => {
    let b = byColor.get(color);
    if (!b) byColor.set(color, (b = new NoteBuilder()));
    return b;
  };
  for (const n of notes) {
    const color = selected.has(n.id) ? selColor : ink;
    if (n.kind === 'text') {
      if (n.text) group.add(textMesh(n.text, n.a, TEXT_H, 0, color, useCache));
      continue;
    }
    const b = n.b ?? n.a;
    const lb = lines(color);
    lb.quad(n.a, b, LINE_W);
    if (n.kind !== 'dim') continue;
    const dx = b.x - n.a.x;
    const dy = b.y - n.a.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-6) continue;
    const ux = dx / L;
    const uy = dy / L;
    // Architectural ticks: 45° slashes through each end.
    const tx = ((ux - uy) / Math.SQRT2) * (TICK / 2);
    const ty = ((uy + ux) / Math.SQRT2) * (TICK / 2);
    for (const e of [n.a, b]) lb.quad({ x: e.x - tx, y: e.y - ty }, { x: e.x + tx, y: e.y + ty }, LINE_W * 1.6);
    // The label above the middle, reading left to right (or bottom to top).
    let angle = Math.atan2(uy, ux);
    if (angle > Math.PI / 2 + 1e-6 || angle <= -Math.PI / 2 + 1e-6) angle += Math.PI;
    const nx = -Math.sin(angle);
    const ny = Math.cos(angle);
    const mid = { x: (n.a.x + b.x) / 2 + nx * 2, y: (n.a.y + b.y) / 2 + ny * 2 };
    group.add(textMesh(dimText(n), mid, DIM_TEXT_H, angle, color, useCache));
  }
  for (const [color, b] of byColor) {
    if (!b.pos.length) continue;
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(b.pos, 3));
    const m = new THREE.Mesh(g, noteMaterial(color));
    m.renderOrder = 20;
    group.add(m);
  }
  return group;
}

function disposeGroup(g: THREE.Object3D): void {
  g.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh) return;
    m.geometry.dispose();
    const mat = m.material as THREE.MeshBasicMaterial;
    if (mat.userData?.ownsMap) mat.map?.dispose();
    mat.dispose();
  });
}

/** Place a group of view-coordinate notes on a section's cut plane. */
function placeOnPlane(group: THREE.Object3D, sec: SectionData): void {
  const f = noteFrame(sec);
  const x = new THREE.Vector3(f.right.x, 0, f.right.y);
  const y = new THREE.Vector3(0, 1, 0);
  const z = new THREE.Vector3(-f.dir.x, 0, -f.dir.y);
  group.matrixAutoUpdate = false;
  group.matrix.makeBasis(x, y, z).setPosition(f.origin.x + f.dir.x * DEPTH, 0, f.origin.y + f.dir.y * DEPTH);
  group.updateMatrixWorld(true);
}

// ---------------------------------------------------------------------------
// The controller: notes in the scene, the annotation tools, selection

const noteRef = (camId: string, noteId: string): string => `${camId}/${noteId}`;

function parseRef(id: string): { camId: string; noteId: string } | null {
  const i = id.lastIndexOf('/');
  return i > 0 ? { camId: id.slice(0, i), noteId: id.slice(i + 1) } : null;
}

function findNote(d: PlanData, id: string): { cam: SavedCamera; note: SectionNote } | null {
  const r = parseRef(id);
  if (!r) return null;
  const cam = findCamera(d, r.camId);
  const note = cam?.notes?.find((n) => n.id === r.noteId);
  return cam && note ? { cam, note } : null;
}

export class SectionNotes {
  private groups = new Map<string, { sig: string; group: THREE.Group }>();
  private preview: THREE.Group | null = null;
  private armed: NoteKind | null = null;
  private start: Vec2 | null = null;
  private cur: Vec2 | null = null;
  private downAt: { x: number; y: number } | null = null;
  private drag: { id: string; from: Vec2; orig: SectionNote } | null = null;
  private shown: THREE.Group | null = null;
  /** Saved camera rendered offscreen right now (thumbnails). */
  renderingCam: string | null = null;

  constructor(
    private app: App,
    private views: CameraViews,
  ) {
    app.store.onChange(() => this.sync());
    app.store.onLoad(() => this.disarm());
    app.editor.onSelectionChange(() => this.sync());
    app.prefs.onChange(() => this.sync(true));
    const el = app.view3d.renderer.domElement;
    el.addEventListener('pointerdown', (e) => this.onDown(e), true);
    el.addEventListener('dblclick', (e) => this.onDouble(e), true);
    window.addEventListener('pointermove', (e) => this.onMove(e));
    window.addEventListener('pointerup', (e) => this.onUp(e), true);
    window.addEventListener('keydown', (e) => this.onKey(e), true);
    views.onChange.push(() => {
      // Leaving the view ends the annotation tool.
      if (this.armed && !this.camera()) this.disarm();
    });
  }

  private get v() {
    return this.app.view3d;
  }

  /** The saved section/elevation camera in front, if annotating it is possible. */
  camera(): SavedCamera | null {
    const a = this.views.active;
    if (!a?.camId || !(a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation')) return null;
    if (this.app.views?.active?.camId !== a.camId) return null;
    const cam = findCamera(this.app.store.data, a.camId);
    return cam && isSectionView(cam) ? cam : null;
  }

  /** Is a section or elevation view (saved or not) in front? */
  sectionInFront(): boolean {
    const a = this.views.active;
    const tab = this.app.views?.active;
    return !!a && (a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation') && !!tab && tab.kind !== 'plan' && !tab.workspace;
  }

  get tool(): NoteKind | null {
    return this.armed;
  }

  /** Start an annotation tool in the view in front. Returns false if no saved section view is in front. */
  arm(kind: NoteKind): boolean {
    if (!this.camera()) {
      if (this.sectionInFront()) this.app.ui.toast('Save this view first (Tools › Active View › Save Active View As…) to annotate it.', 'error');
      return false;
    }
    this.armed = kind;
    this.start = null;
    this.cur = null;
    this.v.renderer.domElement.style.cursor = kind === 'text' ? 'text' : 'crosshair';
    this.hint();
    return true;
  }

  disarm(): void {
    if (!this.armed && !this.start) return;
    this.armed = null;
    this.start = null;
    this.cur = null;
    this.clearPreview();
    this.v.renderer.domElement.style.cursor = '';
    this.app.ui.setHint('');
  }

  private hint(): void {
    const k = this.armed;
    if (!k) return;
    const what = k === 'dim' ? 'Manual Dimension' : k === 'text' ? 'Text' : 'Draw Line';
    this.app.ui.setHint(
      k === 'text'
        ? `${what} in this view: click where the text goes. Esc ends the tool.`
        : this.start
          ? `${what}: click (or release) at the end point. Shift: any angle. Esc cancels.`
          : `${what} in this view: click and drag (or click twice) between two points. Points snap to cut edges and whole inches.`,
    );
  }

  // ---------------------------------------------------------------- scene

  /** Rebuild the note groups that changed (and drop those of deleted cameras). */
  private sync(force = false): void {
    const d = this.app.store.data;
    const vc = viewColors(this.app.prefs);
    const ink = isDarkColor(vc.planBackground) ? '#f2f2f2' : '#111111';
    const selected = new Set(this.app.selection.filter((r) => r.type === 'section-note').map((r) => parseRef(r.id)?.noteId ?? ''));
    const live = new Set<string>();
    for (const cam of camerasOf(d)) {
      if (!cam.notes?.length || !cam.section) continue;
      live.add(cam.id);
      const sig = JSON.stringify([cam.notes, cam.section, ink, vc.selectionLine, cam.notes.filter((n) => selected.has(n.id)).map((n) => n.id)]);
      const cur = this.groups.get(cam.id);
      if (cur && cur.sig === sig && !force) continue;
      if (cur) {
        this.v.scene.remove(cur.group);
        disposeGroup(cur.group);
      }
      const group = buildNotes(cam.notes, ink, selected, vc.selectionLine);
      group.name = 'section-notes';
      placeOnPlane(group, cam.section);
      group.visible = false;
      this.v.scene.add(group);
      this.groups.set(cam.id, { sig, group });
    }
    for (const [id, g] of this.groups) {
      if (live.has(id)) continue;
      this.v.scene.remove(g.group);
      disposeGroup(g.group);
      this.groups.delete(id);
    }
    if (textCache.size > 400) {
      const live = new Set<THREE.Texture>();
      for (const entry of this.groups.values()) {
        entry.group.traverse((o) => {
          const map = ((o as THREE.Mesh).material as THREE.MeshBasicMaterial | undefined)?.map;
          if (map) live.add(map);
        });
      }
      for (const [key, tex] of textCache) {
        if (live.has(tex)) continue;
        tex.dispose();
        textCache.delete(key);
      }
    }
  }

  /** Before a render: show the notes of the camera being rendered (by the live view, a thumbnail or a layout sheet). */
  show(camera: THREE.Camera): void {
    this.hide();
    let id: string | null = null;
    if (camera === this.v.camera) {
      const a = this.views.active;
      if (a?.camId && (a.kind === 'section' || a.kind === 'elevation' || a.kind === 'wall-elevation')) id = a.camId;
    } else if (this.renderingCam) id = this.renderingCam;
    else id = this.match(camera);
    const g = id ? this.groups.get(id) : undefined;
    if (g) {
      g.group.visible = true;
      this.shown = g.group;
    }
    if (this.preview && camera === this.v.camera) this.preview.visible = true;
  }

  hide(): void {
    if (this.shown) this.shown.visible = false;
    this.shown = null;
    if (this.preview) this.preview.visible = false;
  }

  /** A saved section camera whose saved pose this camera has (a layout sheet rendering it). */
  private match(camera: THREE.Camera): string | null {
    if (!(camera as THREE.OrthographicCamera).isOrthographicCamera || !this.groups.size) return null;
    const dir = new THREE.Vector3();
    camera.getWorldDirection(dir);
    for (const id of this.groups.keys()) {
      const c = findCamera(this.app.store.data, id);
      if (!c) continue;
      const p = new THREE.Vector3(c.position.x, c.position.y, c.position.z);
      const t = new THREE.Vector3(c.target.x, c.target.y, c.target.z);
      if (p.distanceTo(camera.position) < 0.5 && t.sub(p).normalize().angleTo(dir) < 0.002) return id;
    }
    return null;
  }

  private clearPreview(): void {
    if (!this.preview) return;
    this.v.scene.remove(this.preview);
    disposeGroup(this.preview);
    this.preview = null;
  }

  private updatePreview(): void {
    this.clearPreview();
    const cam = this.camera();
    if (!cam?.section || !this.armed || !this.start || !this.cur) return;
    const note: SectionNote = { id: 'preview', kind: this.armed, a: this.start, b: this.cur };
    const vc = viewColors(this.app.prefs);
    const g = buildNotes([note], vc.selectionLine, new Set(), vc.selectionLine, false);
    placeOnPlane(g, cam.section);
    g.visible = false;
    this.preview = g;
    this.v.scene.add(g);
  }

  // ---------------------------------------------------------------- pointer

  /** The view point under the mouse (null outside a saved section view). */
  private pointAt(e: { clientX: number; clientY: number }): Vec2 | null {
    const cam = this.camera();
    if (!cam?.section) return null;
    const el = this.v.renderer.domElement;
    const rect = el.getBoundingClientRect();
    const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, this.v.camera);
    const f = noteFrame(cam.section);
    const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(new THREE.Vector3(f.dir.x, 0, f.dir.y), new THREE.Vector3(f.origin.x, 0, f.origin.y));
    const hit = ray.ray.intersectPlane(plane, new THREE.Vector3());
    if (!hit) return null;
    return { x: (hit.x - f.origin.x) * f.right.x + (hit.z - f.origin.y) * f.right.y, y: hit.y };
  }

  /** View inches per screen pixel. */
  private inchesPerPixel(): number {
    const o = this.v.orthoCamera;
    const h = this.v.renderer.domElement.clientHeight || 1;
    return o ? (o.top - o.bottom) / Math.max(o.zoom, 1e-6) / h : 1;
  }

  private snapTargets(cam: SavedCamera): Vec2[] {
    const pts: Vec2[] = [];
    if (!cam.section) return pts;
    for (const p of this.views.capPoints) pts.push({ x: viewX(cam.section, p.x), y: p.y });
    for (const n of cam.notes ?? []) {
      pts.push(n.a);
      if (n.b) pts.push(n.b);
    }
    return pts;
  }

  private snapped(e: PointerEvent, from: Vec2 | null): Vec2 | null {
    const cam = this.camera();
    const p = this.pointAt(e);
    if (!cam || !p) return null;
    let q = snapNote(p, this.snapTargets(cam), this.inchesPerPixel() * 10);
    if (from && this.armed !== 'text') q = lockAxis(from, q, e.shiftKey);
    return q;
  }

  private stop(e: Event): void {
    e.preventDefault();
    e.stopImmediatePropagation();
  }

  private onDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    const cam = this.camera();
    if (!cam) return;
    if (this.armed) {
      this.stop(e);
      const p = this.snapped(e, this.start);
      if (!p) return;
      this.downAt = { x: e.clientX, y: e.clientY };
      if (this.armed === 'text') return;
      if (!this.start) {
        this.start = p;
        this.cur = p;
      } else {
        this.cur = p;
        this.finish();
      }
      this.hint();
      return;
    }
    if (this.app.tool !== 'select') return;
    // Select Objects: a click on a note selects it; dragging moves it.
    const p = this.pointAt(e);
    if (!p) return;
    const tol = this.inchesPerPixel() * 6;
    const hit = (cam.notes ?? []).map((n) => ({ n, d: noteDistance(n, p) })).filter((h) => h.d <= tol).sort((a, b) => a.d - b.d)[0];
    if (!hit) return;
    this.stop(e);
    const id = noteRef(cam.id, hit.n.id);
    if (e.shiftKey || e.ctrlKey) {
      const has = this.app.selection.some((r) => r.type === 'section-note' && r.id === id);
      this.app.select(has ? this.app.selection.filter((r) => r.id !== id) : [...this.app.selection, { type: 'section-note', id }]);
      return;
    }
    this.app.select({ type: 'section-note', id });
    this.drag = { id, from: p, orig: JSON.parse(JSON.stringify(hit.n)) as SectionNote };
    this.downAt = { x: e.clientX, y: e.clientY };
  }

  private onMove(e: PointerEvent): void {
    if (this.drag) {
      if (this.downAt && Math.hypot(e.clientX - this.downAt.x, e.clientY - this.downAt.y) < 3) return;
      const p = this.pointAt(e);
      if (!p) return;
      const store = this.app.store;
      if (!store.previewing) store.beginPreview();
      const { id, from, orig } = this.drag;
      const dx = Math.round(p.x - from.x);
      const dy = Math.round(p.y - from.y);
      store.preview((d) => {
        const f = findNote(d, id);
        if (!f) return;
        f.note.a = { x: orig.a.x + dx, y: orig.a.y + dy };
        if (orig.b) f.note.b = { x: orig.b.x + dx, y: orig.b.y + dy };
      });
      return;
    }
    if (!this.armed || !this.start) return;
    if ((e.target as HTMLElement | null) !== this.v.renderer.domElement && !this.downAt) return;
    const q = this.snapped(e, this.start);
    if (!q) return;
    this.cur = q;
    this.updatePreview();
  }

  private onUp(e: PointerEvent): void {
    if (this.drag) {
      this.drag = null;
      this.downAt = null;
      if (this.app.store.previewing) this.app.store.endPreview();
      return;
    }
    if (!this.armed || !this.downAt) return;
    const moved = Math.hypot(e.clientX - this.downAt.x, e.clientY - this.downAt.y) > 4;
    this.downAt = null;
    if (e.target === this.v.renderer.domElement) this.stop(e);
    if (this.armed === 'text') {
      const p = this.snapped(e, null);
      if (p) void this.addText(p);
      return;
    }
    // Click-and-drag: the release is the end point.
    if (moved && this.start) {
      const q = this.snapped(e, this.start);
      if (q) this.cur = q;
      this.finish();
    }
  }

  private onDouble(e: MouseEvent): void {
    if (this.armed) {
      this.stop(e);
      return;
    }
    const cam = this.camera();
    if (!cam || this.app.tool !== 'select') return;
    const p = this.pointAt(e);
    if (!p) return;
    const tol = this.inchesPerPixel() * 6;
    const hit = (cam.notes ?? []).find((n) => n.kind === 'text' && noteDistance(n, p) <= tol);
    if (!hit) return;
    this.stop(e);
    void this.editText(noteRef(cam.id, hit.id));
  }

  private onKey(e: KeyboardEvent): void {
    const t = e.target as HTMLElement | null;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable)) return;
    if ((e.key === 'Delete' || e.key === 'Backspace') && !this.armed && this.camera()) {
      // Delete the selected annotations (plan keys do not reach the plan from a 3D view).
      const sel = this.app.selection;
      if (sel.length && sel.every((r) => r.type === 'section-note')) {
        this.stop(e);
        this.app.editor.deleteSelection();
      }
      return;
    }
    if (e.key !== 'Escape' || !this.armed) return;
    this.stop(e);
    if (this.start) {
      this.start = null;
      this.cur = null;
      this.clearPreview();
      this.hint();
    } else this.disarm();
  }

  private finish(): void {
    const cam = this.camera();
    const a = this.start;
    const b = this.cur;
    const kind = this.armed;
    this.start = null;
    this.cur = null;
    this.clearPreview();
    this.hint();
    if (!cam || !a || !b || !kind || Math.hypot(b.x - a.x, b.y - a.y) < 1) return;
    this.add(cam.id, { id: newId('sn'), kind, a, b });
  }

  private add(camId: string, note: SectionNote): void {
    this.app.store.commit((d) => {
      const c = findCamera(d, camId);
      if (!c) return;
      c.notes = [...(c.notes ?? []), note];
    });
  }

  private async addText(at: Vec2): Promise<void> {
    const cam = this.camera();
    if (!cam) return;
    const text = (await this.app.ui.prompt('Text', ''))?.trim();
    if (!text) return;
    this.add(cam.id, { id: newId('sn'), kind: 'text', a: at, text });
  }

  async editText(id: string): Promise<void> {
    const f = findNote(this.app.store.data, id);
    if (!f || f.note.kind !== 'text') return;
    const text = (await this.app.ui.prompt('Text', f.note.text ?? ''))?.trim();
    if (!text || text === f.note.text) return;
    this.app.store.commit((d) => {
      const g = findNote(d, id);
      if (g) g.note.text = text;
    });
  }
}

// ---------------------------------------------------------------------------
// Entity type: select, move, delete and edit notes

let controller: SectionNotes | null = null;

export function setNotesController(c: SectionNotes): void {
  controller = c;
}

registerEntityType({
  id: 'section-note',
  title(app, id) {
    const f = findNote(app.store.data, id);
    return f ? NOTE_LABEL[f.note.kind] : 'Annotation';
  },
  exists: (app, id) => !!findNote(app.store.data, id),
  remove(d, id) {
    const r = parseRef(id);
    const cam = r ? findCamera(d, r.camId) : undefined;
    if (cam?.notes) {
      cam.notes = cam.notes.filter((n) => n.id !== r!.noteId);
      if (!cam.notes.length) delete cam.notes;
    }
  },
  open(app, id) {
    const f = findNote(app.store.data, id);
    if (f?.note.kind === 'text') void controller?.editText(id);
    else app.ui.showPanel('properties');
  },
});

registerProps({
  id: 'section-note',
  type: 'section-note',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const f = findNote(app.store.data, ref.id);
    if (!f) return null;
    const n = f.note;
    const edit = (fn: (note: SectionNote) => void): void =>
      app.store.commit((d) => {
        const g = findNote(d, ref.id);
        if (g) fn(g.note);
      });
    if (n.kind === 'text') {
      return [{ title: 'Text', order: 0, fields: [{ kind: 'text', label: 'Text', value: n.text ?? '', multiline: true, set: (v) => v.trim() && edit((x) => (x.text = v.trim())) }] }];
    }
    const b = n.b ?? n.a;
    return [
      {
        title: NOTE_LABEL[n.kind],
        order: 0,
        fields: [
          { kind: 'info', label: 'Length', value: dimText(n) },
          { kind: 'info', label: 'Start', value: `${formatLength(n.a.x)}, ${formatLength(n.a.y)}` },
          { kind: 'info', label: 'End', value: `${formatLength(b.x)}, ${formatLength(b.y)}` },
        ],
      },
    ];
  },
});
