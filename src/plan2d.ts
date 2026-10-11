// The 2D floor-plan editor: draws the plan on a canvas and handles the
// select / wall / door / window tools.

import {
  Vec2,
  add,
  closestOnSegment,
  dist,
  dot,
  labelPoint,
  norm,
  perp,
  samePoint,
  scale,
  sub,
  v,
} from './geometry';
import {
  DEFAULTS,
  Opening,
  OpeningKind,
  PlanStore,
  Wall,
  addWall,
  clampOpening,
  deleteOpening,
  deleteWall,
  moveJoint,
  newId,
  pointOnWall,
  splitAtPoint,
  wallDir,
  wallLength,
} from './model';
import { formatArea, formatLength, parseLength } from './units';

export type Tool = 'select' | 'wall' | 'door' | 'window';

export type Selection = { type: 'wall'; id: string } | { type: 'opening'; id: string } | null;

const SNAP_PX = 12;

type Drag =
  | { kind: 'pan'; startScreen: Vec2; startOrigin: Vec2 }
  | { kind: 'joint'; from: Vec2; current: Vec2 }
  | { kind: 'wall'; id: string; startMouse: Vec2; a0: Vec2; b0: Vec2 }
  | { kind: 'opening'; id: string };

interface Colors {
  bg: string;
  gridMinor: string;
  gridMajor: string;
  wallFill: string;
  wallStroke: string;
  roomFill: string;
  roomText: string;
  select: string;
  preview: string;
  window: string;
  door: string;
  dim: string;
  camera: string;
}

const COLORS: Colors = {
  bg: '#f7f6f2',
  gridMinor: '#e8e6df',
  gridMajor: '#d6d3c9',
  wallFill: '#3b3a36',
  wallStroke: '#1e1d1b',
  roomFill: 'rgba(214, 196, 160, 0.28)',
  roomText: '#5b5446',
  select: '#2f7de1',
  preview: '#2f7de1',
  window: '#7cc4e8',
  door: '#8a6a45',
  dim: '#2f7de1',
  camera: '#e0552f',
};

export class PlanEditor {
  tool: Tool = 'select';
  selection: Selection = null;
  /** Wall settings used for new walls. */
  wallThickness = DEFAULTS.wallThickness;
  wallHeight = DEFAULTS.wallHeight;
  /** Position/heading of the walkthrough camera, drawn as a marker when set. */
  cameraMarker: { p: Vec2; heading: number } | null = null;

  onSelectionChange: () => void = () => {};
  onStatus: (hint: string, coords: string) => void = () => {};

  private ctx: CanvasRenderingContext2D;
  /** Pixels per inch. */
  private zoom = 1.2;
  /** Plan coordinate shown at the canvas's top-left corner. */
  private origin: Vec2 = v(-60, -60);
  private mouse: Vec2 = v(0, 0); // plan coords
  private hover: Selection = null;
  private drag: Drag | null = null;
  private spaceDown = false;

  // Wall tool state
  private chainStart: Vec2 | null = null;
  private lastPoint: Vec2 | null = null;
  private snapPoint: Vec2 | null = null;
  private snapKind: 'joint' | 'wall' | 'grid' | 'angle' | null = null;
  private typedLength = '';

  private needsDraw = true;
  private hasFitted = false;

  constructor(
    private canvas: HTMLCanvasElement,
    private store: PlanStore,
    private lengthEntry: HTMLElement,
  ) {
    this.ctx = canvas.getContext('2d')!;
    store.onChange(() => {
      this.validateSelection();
      this.requestDraw();
    });
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement!);
    canvas.addEventListener('pointerdown', (e) => this.onPointerDown(e));
    canvas.addEventListener('pointermove', (e) => this.onPointerMove(e));
    canvas.addEventListener('pointerup', (e) => this.onPointerUp(e));
    canvas.addEventListener('dblclick', () => this.finishChain());
    canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener('pointerleave', () => {
      this.hover = null;
      this.requestDraw();
    });
    const loop = (): void => {
      if (this.needsDraw) {
        this.needsDraw = false;
        this.draw();
      }
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
    this.resize();
  }

  requestDraw(): void {
    this.needsDraw = true;
  }

  setTool(tool: Tool): void {
    this.finishChain();
    this.tool = tool;
    if (tool !== 'select') this.setSelection(null);
    this.canvas.style.cursor = tool === 'select' ? 'default' : 'crosshair';
    this.updateHint();
    this.requestDraw();
  }

  setSelection(sel: Selection): void {
    const same = JSON.stringify(sel) === JSON.stringify(this.selection);
    this.selection = sel;
    if (!same) this.onSelectionChange();
    this.requestDraw();
  }

  /** Zoom and pan so the whole plan is visible. */
  fitToPlan(): void {
    const walls = this.store.data.walls;
    const w = this.canvas.clientWidth;
    const h = this.canvas.clientHeight;
    if (w === 0 || h === 0) return;
    if (walls.length === 0) {
      this.zoom = 1.2;
      this.origin = v(-60, -60);
    } else {
      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const wall of walls)
        for (const p of [wall.a, wall.b]) {
          minX = Math.min(minX, p.x);
          minY = Math.min(minY, p.y);
          maxX = Math.max(maxX, p.x);
          maxY = Math.max(maxY, p.y);
        }
      const pad = 48;
      this.zoom = Math.min((w - pad * 2) / Math.max(maxX - minX, 60), (h - pad * 2) / Math.max(maxY - minY, 60));
      this.zoom = Math.max(0.15, Math.min(8, this.zoom));
      this.origin = v((minX + maxX) / 2 - w / 2 / this.zoom, (minY + maxY) / 2 - h / 2 / this.zoom);
    }
    this.hasFitted = true;
    this.requestDraw();
  }

  // ---------------------------------------------------------------- input

  handleKey(e: KeyboardEvent): boolean {
    if (e.key === ' ') {
      this.spaceDown = e.type === 'keydown';
      return false;
    }
    if (e.type !== 'keydown') return false;

    if (this.tool === 'wall' && this.lastPoint) {
      if (/^[0-9.'"\/ -]$/.test(e.key) && !(e.key === ' ' && this.typedLength === '')) {
        this.typedLength += e.key;
        this.showTypedLength();
        return true;
      }
      if (e.key === 'Backspace' && this.typedLength) {
        this.typedLength = this.typedLength.slice(0, -1);
        this.showTypedLength();
        return true;
      }
      if (e.key === 'Enter') {
        this.commitTypedLength();
        return true;
      }
    }

    if (e.key === 'Escape') {
      if (this.drag) {
        this.store.cancelPreview();
        this.drag = null;
      } else if (this.lastPoint) this.finishChain();
      else this.setSelection(null);
      return true;
    }
    if ((e.key === 'Delete' || e.key === 'Backspace') && this.selection) {
      this.deleteSelection();
      return true;
    }
    if ((e.key === 'f' || e.key === 'F') && this.selection?.type === 'opening') {
      this.flipSelectedDoor(e.shiftKey);
      return true;
    }
    return false;
  }

  deleteSelection(): void {
    const sel = this.selection;
    if (!sel) return;
    this.store.commit((d) => (sel.type === 'wall' ? deleteWall(d, sel.id) : deleteOpening(d, sel.id)));
    this.setSelection(null);
  }

  /** Cycle the door's hinge side; with shift, flip the swing direction instead. */
  flipSelectedDoor(swing: boolean): void {
    const sel = this.selection;
    if (sel?.type !== 'opening') return;
    this.store.commit((d) => {
      const o = d.openings.find((x) => x.id === sel.id);
      if (!o || o.kind !== 'door') return;
      if (swing) o.swingRight = !o.swingRight;
      else o.hingeAtB = !o.hingeAtB;
    });
  }

  private toPlan(e: { offsetX: number; offsetY: number }): Vec2 {
    return v(this.origin.x + e.offsetX / this.zoom, this.origin.y + e.offsetY / this.zoom);
  }

  private toScreen(p: Vec2): Vec2 {
    return v((p.x - this.origin.x) * this.zoom, (p.y - this.origin.y) * this.zoom);
  }

  private onPointerDown(e: PointerEvent): void {
    this.canvas.setPointerCapture(e.pointerId);
    this.canvas.focus();
    const p = this.toPlan(e);
    this.mouse = p;

    if (e.button === 1 || e.button === 2 || (e.button === 0 && this.spaceDown)) {
      if (e.button === 2 && this.tool === 'wall' && this.lastPoint) {
        this.finishChain();
        return;
      }
      this.drag = { kind: 'pan', startScreen: v(e.offsetX, e.offsetY), startOrigin: { ...this.origin } };
      this.canvas.style.cursor = 'grabbing';
      return;
    }
    if (e.button !== 0) return;

    switch (this.tool) {
      case 'wall':
        this.wallClick(e.shiftKey);
        break;
      case 'door':
      case 'window':
        this.placeOpening(this.tool, p);
        break;
      case 'select':
        this.selectDown(p);
        break;
    }
  }

  private onPointerMove(e: PointerEvent): void {
    const p = this.toPlan(e);
    this.mouse = p;

    const drag = this.drag;
    if (drag?.kind === 'pan') {
      this.origin = v(
        drag.startOrigin.x - (e.offsetX - drag.startScreen.x) / this.zoom,
        drag.startOrigin.y - (e.offsetY - drag.startScreen.y) / this.zoom,
      );
    } else if (drag?.kind === 'joint') {
      const target = this.snap(p, e.shiftKey, drag.from).point;
      this.store.preview((d) => moveJoint(d, drag.current, target));
      drag.current = target;
    } else if (drag?.kind === 'wall') {
      // Move the wall perpendicular to itself, dragging connected walls along.
      const w = this.store.wall(drag.id);
      if (w) {
        const n = perp(norm(sub(drag.b0, drag.a0)));
        const along = Math.round(dot(sub(p, drag.startMouse), n));
        const newA = add(drag.a0, scale(n, along));
        const newB = add(drag.b0, scale(n, along));
        const curA = { ...w.a };
        const curB = { ...w.b };
        this.store.preview((d) => {
          moveJoint(d, curA, newA);
          moveJoint(d, curB, newB);
        });
      }
    } else if (drag?.kind === 'opening') {
      const o = this.store.opening(drag.id);
      const w = o && this.store.wall(o.wallId);
      if (o && w) {
        const offset = Math.round(dot(sub(p, w.a), wallDir(w)));
        this.store.preview((d) => {
          const oo = d.openings.find((x) => x.id === drag.id)!;
          oo.offset = offset;
          clampOpening(d.walls.find((x) => x.id === oo.wallId)!, oo);
        });
      }
    } else if (this.tool === 'wall') {
      const s = this.snap(p, e.shiftKey, this.lastPoint);
      this.snapPoint = s.point;
      this.snapKind = s.kind;
    } else {
      this.hover = this.hitTest(p);
    }
    this.updateStatus();
    this.requestDraw();
  }

  private onPointerUp(e: PointerEvent): void {
    if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    const drag = this.drag;
    this.drag = null;
    if (!drag) return;
    if (drag.kind === 'pan') {
      this.canvas.style.cursor = this.tool === 'select' ? 'default' : 'crosshair';
      return;
    }
    if (drag.kind === 'joint') {
      const at = drag.current;
      this.store.preview((d) => splitAtPoint(d, at));
    }
    this.store.endPreview();
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const before = this.toPlan(e);
    const factor = Math.exp(-e.deltaY * 0.0015);
    this.zoom = Math.max(0.1, Math.min(10, this.zoom * factor));
    // Keep the point under the cursor fixed.
    this.origin = v(before.x - e.offsetX / this.zoom, before.y - e.offsetY / this.zoom);
    this.requestDraw();
  }

  // ---------------------------------------------------------------- snapping

  /**
   * Snap priority: existing joints, then points on walls, then (relative to
   * `from`) 15-degree angles with whole-inch lengths, else the 1" grid.
   * Shift disables angle snapping.
   */
  private snap(p: Vec2, free: boolean, from: Vec2 | null): { point: Vec2; kind: PlanEditor['snapKind'] } {
    const tol = SNAP_PX / this.zoom;
    let best: Vec2 | null = null;
    let bestD = tol;
    for (const w of this.store.data.walls) {
      for (const q of [w.a, w.b]) {
        const d = dist(p, q);
        if (d < bestD && !(this.drag?.kind === 'joint' && samePoint(q, this.drag.current))) {
          best = q;
          bestD = d;
        }
      }
    }
    if (best) return { point: { ...best }, kind: 'joint' };

    if (from && !free) {
      const delta = sub(p, from);
      const L = Math.round(dist(p, from));
      const step = Math.PI / 12;
      const ang = Math.round(Math.atan2(delta.y, delta.x) / step) * step;
      const q = v(from.x + Math.cos(ang) * L, from.y + Math.sin(ang) * L);
      // Clean up floating-point noise on axis-aligned results.
      q.x = Math.abs(q.x - Math.round(q.x)) < 1e-6 ? Math.round(q.x) : q.x;
      q.y = Math.abs(q.y - Math.round(q.y)) < 1e-6 ? Math.round(q.y) : q.y;
      const onWall = this.snapToWall(q, tol);
      if (onWall) return { point: onWall, kind: 'wall' };
      return { point: q, kind: 'angle' };
    }
    const onWall = this.snapToWall(p, tol);
    if (onWall) return { point: onWall, kind: 'wall' };
    return { point: v(Math.round(p.x), Math.round(p.y)), kind: 'grid' };
  }

  private snapToWall(p: Vec2, tol: number): Vec2 | null {
    let best: Vec2 | null = null;
    let bestD = tol;
    for (const w of this.store.data.walls) {
      const c = closestOnSegment(p, w.a, w.b);
      if (c.d < bestD && c.t > 0 && c.t < 1) {
        best = c.point;
        bestD = c.d;
      }
    }
    return best;
  }

  // ---------------------------------------------------------------- wall tool

  private wallClick(free: boolean): void {
    const s = this.snap(this.mouse, free, this.lastPoint);
    this.placeWallPoint(s.point);
  }

  private placeWallPoint(pt: Vec2): void {
    if (!this.lastPoint) {
      this.chainStart = pt;
      this.lastPoint = pt;
      this.updateHint();
      this.requestDraw();
      return;
    }
    if (dist(pt, this.lastPoint) < 1) return;
    const from = this.lastPoint;
    this.store.commit((d) => addWall(d, from, pt, this.wallThickness, this.wallHeight));
    this.typedLength = '';
    this.showTypedLength();
    // Clicking back on the chain's start (or any existing joint) closes it.
    const closes = this.chainStart && samePoint(pt, this.chainStart);
    if (closes) this.finishChain();
    else this.lastPoint = pt;
    this.requestDraw();
  }

  private commitTypedLength(): void {
    const L = parseLength(this.typedLength);
    if (!this.lastPoint || L === null || L <= 0) {
      this.typedLength = '';
      this.showTypedLength();
      return;
    }
    const target = this.snapPoint ?? this.mouse;
    let dir = norm(sub(target, this.lastPoint));
    if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
    this.placeWallPoint(add(this.lastPoint, scale(dir, L)));
  }

  private showTypedLength(): void {
    if (this.typedLength) {
      this.lengthEntry.hidden = false;
      this.lengthEntry.textContent = `Length: ${this.typedLength}`;
    } else {
      this.lengthEntry.hidden = true;
    }
  }

  finishChain(): void {
    this.chainStart = null;
    this.lastPoint = null;
    this.typedLength = '';
    this.showTypedLength();
    this.updateHint();
    this.requestDraw();
  }

  // ---------------------------------------------------------------- doors/windows

  private placeOpening(kind: OpeningKind, p: Vec2): void {
    const hit = this.nearestWall(p, 24 / this.zoom + 6);
    if (!hit) return;
    const def = kind === 'door' ? DEFAULTS.door : DEFAULTS.window;
    const w = hit.wall;
    const offset = Math.round(dot(sub(hit.point, w.a), wallDir(w)));
    const o: Opening = { id: newId('o'), wallId: w.id, kind, offset, ...def };
    o.height = Math.min(o.height, w.height - o.sill - 2);
    if (wallLength(w) < o.width + w.thickness + 2) return;
    this.store.commit((d) => {
      clampOpening(w, o);
      d.openings.push(o);
    });
  }

  private nearestWall(p: Vec2, maxD: number): { wall: Wall; point: Vec2 } | null {
    let best: { wall: Wall; point: Vec2 } | null = null;
    let bestD = maxD;
    for (const w of this.store.data.walls) {
      const c = closestOnSegment(p, w.a, w.b);
      if (c.d < bestD) {
        bestD = c.d;
        best = { wall: w, point: c.point };
      }
    }
    return best;
  }

  // ---------------------------------------------------------------- select tool

  private hitTest(p: Vec2): Selection {
    const pad = 4 / this.zoom;
    for (const o of this.store.data.openings) {
      const w = this.store.wall(o.wallId);
      if (!w) continue;
      const local = dot(sub(p, w.a), wallDir(w));
      const across = Math.abs(dot(sub(p, w.a), perp(wallDir(w))));
      if (Math.abs(local - o.offset) <= o.width / 2 + pad && across <= w.thickness / 2 + pad) {
        return { type: 'opening', id: o.id };
      }
    }
    const hit = this.nearestWall(p, Infinity);
    if (hit && closestOnSegment(p, hit.wall.a, hit.wall.b).d <= hit.wall.thickness / 2 + pad + 3 / this.zoom) {
      return { type: 'wall', id: hit.wall.id };
    }
    return null;
  }

  private jointAt(p: Vec2): Vec2 | null {
    const tol = 8 / this.zoom;
    for (const w of this.store.data.walls) for (const q of [w.a, w.b]) if (dist(p, q) < tol) return q;
    return null;
  }

  private selectDown(p: Vec2): void {
    // Corner handles of the selected wall take priority.
    if (this.selection?.type === 'wall') {
      const w = this.store.wall(this.selection.id);
      const joint = w && this.jointAt(p);
      if (w && joint && (samePoint(joint, w.a) || samePoint(joint, w.b))) {
        this.store.beginPreview();
        this.drag = { kind: 'joint', from: { ...joint }, current: { ...joint } };
        return;
      }
    }
    const hit = this.hitTest(p);
    this.setSelection(hit);
    if (!hit) {
      const joint = this.jointAt(p);
      if (joint) {
        this.store.beginPreview();
        this.drag = { kind: 'joint', from: { ...joint }, current: { ...joint } };
      }
      return;
    }
    this.store.beginPreview();
    if (hit.type === 'wall') {
      const w = this.store.wall(hit.id)!;
      this.drag = { kind: 'wall', id: w.id, startMouse: p, a0: { ...w.a }, b0: { ...w.b } };
    } else {
      this.drag = { kind: 'opening', id: hit.id };
    }
  }

  private validateSelection(): void {
    const sel = this.selection;
    if (!sel) return;
    const exists = sel.type === 'wall' ? this.store.wall(sel.id) : this.store.opening(sel.id);
    if (!exists) this.setSelection(null);
  }

  // ---------------------------------------------------------------- status

  private updateHint(): void {
    const hints: Record<Tool, string> = {
      select:
        'Click a wall, door or window to select it. Drag to move. Drag corners to reshape. Delete removes. F flips a door (Shift+F flips swing).',
      wall: this.lastPoint
        ? 'Click to add the next corner, or type a length (e.g. 12\'6) and press Enter. Double-click, right-click or Esc to finish. Shift = free angle.'
        : 'Click to start a wall.',
      door: 'Click on a wall to add a door.',
      window: 'Click on a wall to add a window.',
    };
    this.onStatus(hints[this.tool] + '  ·  Wheel = zoom, right-drag = pan', this.coordsText());
  }

  private coordsText(): string {
    const base = `X ${formatLength(this.mouse.x)}  Y ${formatLength(this.mouse.y)}`;
    if (this.tool === 'wall' && this.lastPoint && this.snapPoint) {
      return `${base}  ·  Length ${formatLength(dist(this.lastPoint, this.snapPoint))}`;
    }
    return base;
  }

  private updateStatus(): void {
    this.updateHint();
  }

  // ---------------------------------------------------------------- drawing

  private resize(): void {
    const parent = this.canvas.parentElement!;
    const dpr = window.devicePixelRatio || 1;
    const w = parent.clientWidth;
    const h = parent.clientHeight;
    this.canvas.width = Math.max(1, Math.round(w * dpr));
    this.canvas.height = Math.max(1, Math.round(h * dpr));
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;
    if (!this.hasFitted && w > 0 && h > 0) this.fitToPlan();
    this.requestDraw();
  }

  private draw(): void {
    const ctx = this.ctx;
    const dpr = window.devicePixelRatio || 1;
    const W = this.canvas.width / dpr;
    const H = this.canvas.height / dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = COLORS.bg;
    ctx.fillRect(0, 0, W, H);
    this.drawGrid(W, H);

    // From here on, draw in plan coordinates.
    ctx.save();
    ctx.translate(-this.origin.x * this.zoom, -this.origin.y * this.zoom);
    ctx.scale(this.zoom, this.zoom);
    this.drawRooms();
    this.drawWalls();
    this.drawOpenings();
    this.drawWallPreview();
    ctx.restore();

    this.drawRoomLabels();
    this.drawSelectionDims();
    this.drawCameraMarker();
    this.drawSnapIndicator();
  }

  private drawGrid(W: number, H: number): void {
    const ctx = this.ctx;
    // Pick a grid spacing that stays readable at any zoom.
    const minor = this.zoom * 12 >= 8 ? 12 : this.zoom * 48 >= 8 ? 48 : 120;
    const major = minor === 12 ? 120 : minor === 48 ? 480 : 1200;
    const x0 = Math.floor(this.origin.x / minor) * minor;
    const y0 = Math.floor(this.origin.y / minor) * minor;
    const x1 = this.origin.x + W / this.zoom;
    const y1 = this.origin.y + H / this.zoom;
    ctx.lineWidth = 1;
    for (const pass of ['minor', 'major'] as const) {
      ctx.strokeStyle = pass === 'minor' ? COLORS.gridMinor : COLORS.gridMajor;
      ctx.beginPath();
      for (let x = x0; x <= x1; x += minor) {
        const isMajor = Math.abs(x % major) < 1e-6;
        if ((pass === 'major') !== isMajor) continue;
        const sx = Math.round((x - this.origin.x) * this.zoom) + 0.5;
        ctx.moveTo(sx, 0);
        ctx.lineTo(sx, H);
      }
      for (let y = y0; y <= y1; y += minor) {
        const isMajor = Math.abs(y % major) < 1e-6;
        if ((pass === 'major') !== isMajor) continue;
        const sy = Math.round((y - this.origin.y) * this.zoom) + 0.5;
        ctx.moveTo(0, sy);
        ctx.lineTo(W, sy);
      }
      ctx.stroke();
    }
  }

  private drawRooms(): void {
    const ctx = this.ctx;
    ctx.fillStyle = COLORS.roomFill;
    for (const r of this.store.rooms) {
      ctx.beginPath();
      r.inner.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
      ctx.closePath();
      ctx.fill();
    }
  }

  private wallPath(w: Wall): void {
    const o = this.store.outlines.get(w.id);
    if (!o) return;
    const ctx = this.ctx;
    ctx.beginPath();
    ctx.moveTo(o.aLeft.x, o.aLeft.y);
    ctx.lineTo(o.bLeft.x, o.bLeft.y);
    ctx.lineTo(w.b.x, w.b.y);
    ctx.lineTo(o.bRight.x, o.bRight.y);
    ctx.lineTo(o.aRight.x, o.aRight.y);
    ctx.lineTo(w.a.x, w.a.y);
    ctx.closePath();
  }

  private drawWalls(): void {
    const ctx = this.ctx;
    for (const w of this.store.data.walls) {
      this.wallPath(w);
      const selected = this.selection?.type === 'wall' && this.selection.id === w.id;
      const hovered = this.hover?.type === 'wall' && this.hover.id === w.id;
      ctx.fillStyle = selected ? COLORS.select : hovered ? '#55534d' : COLORS.wallFill;
      ctx.fill();
    }
    // Corner handles for the selected wall.
    if (this.selection?.type === 'wall') {
      const w = this.store.wall(this.selection.id);
      if (w) {
        ctx.fillStyle = '#fff';
        ctx.strokeStyle = COLORS.select;
        ctx.lineWidth = 2 / this.zoom;
        for (const p of [w.a, w.b]) {
          ctx.beginPath();
          ctx.arc(p.x, p.y, 5 / this.zoom, 0, Math.PI * 2);
          ctx.fill();
          ctx.stroke();
        }
      }
    }
  }

  private drawOpenings(): void {
    const ctx = this.ctx;
    for (const o of this.store.data.openings) {
      const w = this.store.wall(o.wallId);
      if (!w) continue;
      const d = wallDir(w);
      const n = perp(d);
      const h = w.thickness / 2;
      const c0 = pointOnWall(w, o.offset - o.width / 2);
      const c1 = pointOnWall(w, o.offset + o.width / 2);
      const selected = this.selection?.type === 'opening' && this.selection.id === o.id;
      const hovered = this.hover?.type === 'opening' && this.hover.id === o.id;

      // Cut the wall: paint the gap with the room/background colour.
      ctx.beginPath();
      const q = [add(c0, scale(n, h + 0.5)), add(c1, scale(n, h + 0.5)), sub(c1, scale(n, h + 0.5)), sub(c0, scale(n, h + 0.5))];
      q.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
      ctx.closePath();
      ctx.fillStyle = COLORS.bg;
      ctx.fill();

      ctx.lineWidth = Math.max(1 / this.zoom, 0.75);
      const accent = selected ? COLORS.select : hovered ? '#55534d' : null;
      if (o.kind === 'window') {
        ctx.fillStyle = accent ?? COLORS.window;
        ctx.strokeStyle = COLORS.wallStroke;
        ctx.beginPath();
        q.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(c0.x, c0.y);
        ctx.lineTo(c1.x, c1.y);
        ctx.stroke();
      } else {
        // Door leaf drawn open at 90 degrees plus its swing arc.
        const hinge = o.hingeAtB ? c1 : c0;
        const free = o.hingeAtB ? c0 : c1;
        const side = o.swingRight ? -1 : 1;
        const face = add(hinge, scale(n, side * h));
        const leafEnd = add(face, scale(n, side * o.width));
        ctx.strokeStyle = accent ?? COLORS.door;
        ctx.lineWidth = Math.max(1.5 / this.zoom, 1.5);
        ctx.beginPath();
        ctx.moveTo(face.x, face.y);
        ctx.lineTo(leafEnd.x, leafEnd.y);
        ctx.stroke();
        ctx.lineWidth = Math.max(1 / this.zoom, 0.75);
        ctx.setLineDash([4 / this.zoom, 3 / this.zoom]);
        const start = Math.atan2(leafEnd.y - face.y, leafEnd.x - face.x);
        const freeFace = add(free, scale(n, side * h));
        const end = Math.atan2(freeFace.y - face.y, freeFace.x - face.x);
        ctx.beginPath();
        // Sweep the short way round between the open leaf and the closed position.
        let delta = end - start;
        while (delta > Math.PI) delta -= Math.PI * 2;
        while (delta < -Math.PI) delta += Math.PI * 2;
        ctx.arc(face.x, face.y, o.width, start, start + delta, delta < 0);
        ctx.stroke();
        ctx.setLineDash([]);
        if (accent) {
          ctx.fillStyle = 'rgba(47,125,225,0.25)';
          ctx.beginPath();
          q.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
          ctx.closePath();
          ctx.fill();
        }
      }
    }
  }

  private drawWallPreview(): void {
    if (this.tool !== 'wall' || !this.lastPoint || !this.snapPoint) return;
    const ctx = this.ctx;
    const a = this.lastPoint;
    const b = this.snapPoint;
    if (dist(a, b) < 0.5) return;
    const n = perp(norm(sub(b, a)));
    const h = this.wallThickness / 2;
    ctx.beginPath();
    [add(a, scale(n, h)), add(b, scale(n, h)), sub(b, scale(n, h)), sub(a, scale(n, h))].forEach((p, i) =>
      i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y),
    );
    ctx.closePath();
    ctx.fillStyle = 'rgba(47,125,225,0.35)';
    ctx.fill();
    ctx.strokeStyle = COLORS.preview;
    ctx.lineWidth = 1 / this.zoom;
    ctx.stroke();
  }

  private drawRoomLabels(): void {
    const ctx = this.ctx;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const r of this.store.rooms) {
      if (r.area < 144 * 4) continue;
      const text = formatArea(r.area);
      ctx.font = '600 12px system-ui, sans-serif';
      // Skip labels that wouldn't fit inside the room at this zoom.
      const xs = r.inner.map((q) => q.x);
      if ((Math.max(...xs) - Math.min(...xs)) * this.zoom < ctx.measureText(text).width + 12) continue;
      const p = this.toScreen(labelPoint(r.inner));
      ctx.fillStyle = COLORS.roomText;
      ctx.fillText(text, p.x, p.y);
    }
  }

  /** Length dimension alongside the selected wall or the wall being drawn. */
  private drawSelectionDims(): void {
    let a: Vec2 | null = null;
    let b: Vec2 | null = null;
    let thickness = this.wallThickness;
    if (this.tool === 'wall' && this.lastPoint && this.snapPoint) {
      a = this.lastPoint;
      b = this.snapPoint;
    } else if (this.selection?.type === 'wall') {
      const w = this.store.wall(this.selection.id);
      if (w) {
        a = w.a;
        b = w.b;
        thickness = w.thickness;
      }
    }
    if (!a || !b || dist(a, b) < 1) return;
    const ctx = this.ctx;
    const n = perp(norm(sub(b, a)));
    const off = thickness / 2 + 18 / this.zoom;
    const sa = this.toScreen(add(a, scale(n, off)));
    const sb = this.toScreen(add(b, scale(n, off)));
    ctx.strokeStyle = COLORS.dim;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(sa.x, sa.y);
    ctx.lineTo(sb.x, sb.y);
    for (const s of [sa, sb]) {
      const t = scale(n, 5);
      ctx.moveTo(s.x - t.x, s.y - t.y);
      ctx.lineTo(s.x + t.x, s.y + t.y);
    }
    ctx.stroke();
    const mid = v((sa.x + sb.x) / 2, (sa.y + sb.y) / 2);
    const text = formatLength(dist(a, b));
    ctx.font = '600 12px system-ui, sans-serif';
    const tw = ctx.measureText(text).width + 8;
    ctx.fillStyle = 'rgba(255,255,255,0.92)';
    ctx.fillRect(mid.x - tw / 2, mid.y - 9, tw, 18);
    ctx.fillStyle = COLORS.dim;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(text, mid.x, mid.y);
  }

  private drawCameraMarker(): void {
    if (!this.cameraMarker) return;
    const ctx = this.ctx;
    const p = this.toScreen(this.cameraMarker.p);
    const hdg = this.cameraMarker.heading;
    ctx.save();
    ctx.translate(p.x, p.y);
    ctx.rotate(hdg);
    ctx.fillStyle = 'rgba(224,85,47,0.18)';
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.arc(0, 0, 60, -0.5, 0.5);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = COLORS.camera;
    ctx.beginPath();
    ctx.moveTo(10, 0);
    ctx.lineTo(-6, -6);
    ctx.lineTo(-6, 6);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }

  private drawSnapIndicator(): void {
    if (this.tool !== 'wall' || !this.snapPoint) return;
    const ctx = this.ctx;
    const p = this.toScreen(this.snapPoint);
    ctx.strokeStyle = this.snapKind === 'joint' ? '#16a34a' : this.snapKind === 'wall' ? '#d97706' : COLORS.preview;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    if (this.snapKind === 'joint') ctx.rect(p.x - 5, p.y - 5, 10, 10);
    else if (this.snapKind === 'wall') {
      ctx.moveTo(p.x - 6, p.y - 6);
      ctx.lineTo(p.x + 6, p.y + 6);
      ctx.moveTo(p.x + 6, p.y - 6);
      ctx.lineTo(p.x - 6, p.y + 6);
    } else {
      ctx.moveTo(p.x - 7, p.y);
      ctx.lineTo(p.x + 7, p.y);
      ctx.moveTo(p.x, p.y - 7);
      ctx.lineTo(p.x, p.y + 7);
    }
    ctx.stroke();
  }
}
