// The house model: walls and the doors/windows set into them, with undo/redo.
// Lengths are inches.

import {
  Vec2,
  add,
  closestOnSegment,
  dist,
  dot,
  norm,
  samePoint,
  scale,
  sub,
  detectRooms,
  computeWallOutlines,
  Room,
  WallOutline,
} from './geometry';

export interface Wall {
  id: string;
  a: Vec2;
  b: Vec2;
  thickness: number;
  height: number;
}

export type OpeningKind = 'door' | 'window';

export interface Opening {
  id: string;
  wallId: string;
  kind: OpeningKind;
  /** Distance from wall end `a` to the opening's center, along the wall. */
  offset: number;
  width: number;
  height: number;
  /** Height of the bottom of the opening above the floor (0 for doors). */
  sill: number;
  /** Doors: hinge at the end nearer `a` (false) or `b` (true). */
  hingeAtB?: boolean;
  /** Doors: swing toward the wall's left side (false) or right side (true). */
  swingRight?: boolean;
}

export interface PlanData {
  version: 1;
  walls: Wall[];
  openings: Opening[];
}

export const DEFAULTS = {
  wallThickness: 6,
  wallHeight: 96,
  door: { width: 36, height: 80, sill: 0 },
  window: { width: 36, height: 48, sill: 36 },
};

let idCounter = 0;
export function newId(prefix: string): string {
  idCounter += 1;
  return `${prefix}${Date.now().toString(36)}${idCounter.toString(36)}`;
}

export function emptyPlan(): PlanData {
  return { version: 1, walls: [], openings: [] };
}

export function wallLength(w: Wall): number {
  return dist(w.a, w.b);
}

export function wallDir(w: Wall): Vec2 {
  return norm(sub(w.b, w.a));
}

export function pointOnWall(w: Wall, offset: number): Vec2 {
  return add(w.a, scale(wallDir(w), offset));
}

type Listener = () => void;

/** Holds the current plan plus history. Every edit goes through `commit`. */
export class PlanStore {
  data: PlanData = emptyPlan();
  private undoStack: string[] = [];
  private redoStack: string[] = [];
  private listeners: Listener[] = [];
  private derivedCache: { rooms: Room[]; outlines: Map<string, WallOutline> } | null = null;
  /** Bumps on every change so views can cheaply tell whether to rebuild. */
  revision = 0;

  onChange(fn: Listener): void {
    this.listeners.push(fn);
  }

  private emit(): void {
    this.derivedCache = null;
    this.revision += 1;
    for (const fn of this.listeners) fn();
  }

  /** Apply an edit as one undoable step. */
  commit(edit: (d: PlanData) => void): void {
    const before = JSON.stringify(this.data);
    edit(this.data);
    this.normalize();
    if (JSON.stringify(this.data) === before) return;
    this.undoStack.push(before);
    if (this.undoStack.length > 200) this.undoStack.shift();
    this.redoStack = [];
    this.emit();
  }

  /**
   * For drags: snapshot once at drag start, then mutate freely with `preview`,
   * then `endPreview` to record a single undo step.
   */
  private previewBase: string | null = null;
  beginPreview(): void {
    this.previewBase = JSON.stringify(this.data);
  }
  preview(edit: (d: PlanData) => void): void {
    edit(this.data);
    this.emit();
  }
  endPreview(): void {
    if (this.previewBase === null) return;
    const base = this.previewBase;
    this.previewBase = null;
    this.normalize();
    if (JSON.stringify(this.data) !== base) {
      this.undoStack.push(base);
      this.redoStack = [];
    }
    this.emit();
  }
  cancelPreview(): void {
    if (this.previewBase === null) return;
    this.data = JSON.parse(this.previewBase);
    this.previewBase = null;
    this.emit();
  }

  undo(): void {
    const prev = this.undoStack.pop();
    if (!prev) return;
    this.redoStack.push(JSON.stringify(this.data));
    this.data = JSON.parse(prev);
    this.emit();
  }

  redo(): void {
    const next = this.redoStack.pop();
    if (!next) return;
    this.undoStack.push(JSON.stringify(this.data));
    this.data = JSON.parse(next);
    this.emit();
  }

  /** Replace the whole plan (open/new). Clears history. */
  load(data: PlanData): void {
    this.data = sanitize(data);
    this.undoStack = [];
    this.redoStack = [];
    this.emit();
  }

  get rooms(): Room[] {
    return this.derived().rooms;
  }

  get outlines(): Map<string, WallOutline> {
    return this.derived().outlines;
  }

  private derived(): { rooms: Room[]; outlines: Map<string, WallOutline> } {
    if (!this.derivedCache) {
      this.derivedCache = {
        rooms: detectRooms(this.data.walls),
        outlines: computeWallOutlines(this.data.walls),
      };
    }
    return this.derivedCache;
  }

  wall(id: string): Wall | undefined {
    return this.data.walls.find((w) => w.id === id);
  }

  opening(id: string): Opening | undefined {
    return this.data.openings.find((o) => o.id === id);
  }

  /** Remove zero-length walls and orphaned openings; keep openings inside their wall. */
  private normalize(): void {
    const d = this.data;
    d.walls = d.walls.filter((w) => dist(w.a, w.b) >= 1);
    const ids = new Set(d.walls.map((w) => w.id));
    d.openings = d.openings.filter((o) => ids.has(o.wallId));
    for (const o of d.openings) clampOpening(this.wall(o.wallId)!, o);
    d.openings = d.openings.filter((o) => o.width > 1);
  }
}

export function clampOpening(w: Wall, o: Opening): void {
  const L = wallLength(w);
  const margin = Math.min(w.thickness / 2 + 1, L / 4);
  o.width = Math.min(o.width, L - 2 * margin);
  o.offset = Math.max(margin + o.width / 2, Math.min(L - margin - o.width / 2, o.offset));
  o.height = Math.max(1, Math.min(o.height, w.height - o.sill));
  o.sill = Math.max(0, Math.min(o.sill, w.height - 1));
}

function sanitize(raw: PlanData): PlanData {
  if (!raw || raw.version !== 1 || !Array.isArray(raw.walls) || !Array.isArray(raw.openings)) {
    throw new Error('This file is not a Open 3D House Designer plan.');
  }
  return {
    version: 1,
    walls: raw.walls.map((w) => ({
      id: String(w.id),
      a: { x: +w.a.x, y: +w.a.y },
      b: { x: +w.b.x, y: +w.b.y },
      thickness: +w.thickness || DEFAULTS.wallThickness,
      height: +w.height || DEFAULTS.wallHeight,
    })),
    openings: raw.openings.map((o) => ({ ...o, id: String(o.id), wallId: String(o.wallId) })),
  };
}

// ---------------------------------------------------------------------------
// Edit operations (call inside store.commit / store.preview)

/**
 * Split `wall` at point p (which should lie on it). Openings move to whichever
 * piece contains their center. Returns the new second piece.
 */
export function splitWall(d: PlanData, wall: Wall, p: Vec2): Wall | null {
  const L = wallLength(wall);
  const t = dot(sub(p, wall.a), wallDir(wall));
  if (t < 1 || t > L - 1) return null;
  const second: Wall = { ...wall, id: newId('w'), a: { ...p }, b: { ...wall.b } };
  wall.b = { ...p };
  d.walls.push(second);
  for (const o of d.openings) {
    if (o.wallId !== wall.id) continue;
    if (o.offset > t) {
      o.wallId = second.id;
      o.offset -= t;
    }
  }
  return second;
}

/** If p lands on the middle of an existing wall, split it there so walls join. */
export function splitAtPoint(d: PlanData, p: Vec2, exceptIds: string[] = []): void {
  for (const w of [...d.walls]) {
    if (exceptIds.includes(w.id)) continue;
    if (samePoint(w.a, p) || samePoint(w.b, p)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d < 0.5) splitWall(d, w, c.point);
  }
}

export function addWall(d: PlanData, a: Vec2, b: Vec2, thickness: number, height: number): Wall {
  splitAtPoint(d, a);
  splitAtPoint(d, b);
  const w: Wall = { id: newId('w'), a: { ...a }, b: { ...b }, thickness, height };
  d.walls.push(w);
  return w;
}

/** Move every wall end that sits at `from` to `to`. */
export function moveJoint(d: PlanData, from: Vec2, to: Vec2): void {
  for (const w of d.walls) {
    if (samePoint(w.a, from)) w.a = { ...to };
    if (samePoint(w.b, from)) w.b = { ...to };
  }
}

export function deleteWall(d: PlanData, id: string): void {
  d.walls = d.walls.filter((w) => w.id !== id);
  d.openings = d.openings.filter((o) => o.wallId !== id);
}

export function deleteOpening(d: PlanData, id: string): void {
  d.openings = d.openings.filter((o) => o.id !== id);
}

// ---------------------------------------------------------------------------
// Sample house: a 44' x 32' single-storey plan with a few rooms.

export function samplePlan(): PlanData {
  const d = emptyPlan();
  const T = DEFAULTS.wallThickness;
  const H = DEFAULTS.wallHeight;
  const ft = (n: number): number => n * 12;
  const P = (x: number, y: number): Vec2 => ({ x: ft(x), y: ft(y) });

  // Exterior
  const ext = [P(0, 0), P(44, 0), P(44, 32), P(0, 32)];
  for (let i = 0; i < 4; i++) addWall(d, ext[i], ext[(i + 1) % 4], T, H);
  // Interior: living/kitchen on the left, bedrooms on the right with a hall.
  addWall(d, P(24, 0), P(24, 32), 4.5, H);
  addWall(d, P(24, 14), P(44, 14), 4.5, H);
  addWall(d, P(24, 19), P(44, 19), 4.5, H);
  addWall(d, P(34, 19), P(34, 32), 4.5, H);
  addWall(d, P(34, 0), P(34, 14), 4.5, H);
  addWall(d, P(0, 18), P(12, 18), 4.5, H);

  const find = (a: Vec2, b: Vec2): Wall => {
    const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    const w = d.walls.find((w) => closestOnSegment(mid, w.a, w.b).d < 1)!;
    return w;
  };
  const place = (a: Vec2, b: Vec2, kind: OpeningKind, atFt: Vec2, extra: Partial<Opening> = {}): void => {
    const w = find(a, b);
    const offset = dist(w.a, atFt);
    const def = kind === 'door' ? DEFAULTS.door : DEFAULTS.window;
    d.openings.push({ id: newId('o'), wallId: w.id, kind, offset, ...def, ...extra });
  };

  // Front door and windows on the bottom (y = 32) wall
  place(P(0, 32), P(24, 32), 'door', P(16, 32));
  place(P(0, 32), P(24, 32), 'window', P(6, 32), { width: 60 });
  place(P(24, 32), P(34, 32), 'window', P(29, 32));
  place(P(34, 32), P(44, 32), 'window', P(39, 32));
  // Back windows (y = 0)
  place(P(0, 0), P(24, 0), 'window', P(6, 0), { width: 48, sill: 42, height: 42 });
  place(P(0, 0), P(24, 0), 'window', P(17, 0), { width: 72 });
  place(P(24, 0), P(34, 0), 'window', P(29, 0));
  place(P(34, 0), P(44, 0), 'window', P(39, 0));
  // Side windows
  place(P(44, 0), P(44, 14), 'window', P(44, 7));
  place(P(44, 19), P(44, 32), 'window', P(44, 26));
  place(P(0, 0), P(0, 18), 'window', P(0, 9), { width: 48 });
  // Interior doors
  place(P(24, 14), P(24, 19), 'door', P(24, 16.5), { width: 32, swingRight: true });
  place(P(24, 14), P(34, 14), 'door', P(29, 14), { width: 30 });
  place(P(34, 14), P(44, 14), 'door', P(39, 14), { width: 30, hingeAtB: true });
  place(P(24, 19), P(34, 19), 'door', P(29, 19), { width: 30, swingRight: true });
  place(P(34, 19), P(44, 19), 'door', P(39, 19), { width: 30, swingRight: true, hingeAtB: true });
  // Opening between kitchen area and living room
  place(P(0, 18), P(12, 18), 'door', P(8, 18), { width: 32 });
  for (const o of d.openings) clampOpening(d.walls.find((w) => w.id === o.wallId)!, o);
  return d;
}
