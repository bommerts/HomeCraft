// Small pieces shared by the wall entity, the drawing tools and the wall
// specification panels: preview colours, the length dimension drawn while
// drawing, Chief's hold keys and wall snapping, and the defaults (size, Wall
// Type) of newly drawn walls.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { wallKinds, type SnapOptions, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';

export const WALL_FILL = '#3b3a36';
export const PREVIEW = '#2f7de1';

/** Pointer travel (screen px) that turns a press into a click-and-drag. */
export const DRAG_PX = 6;

export const findWall = (d: PlanData, id: string): Wall | undefined => d.walls.find((w) => w.id === id);

export function kindLabel(kind: string | undefined): string {
  if (!kind || kind === 'wall') return 'Wall';
  return wallKinds.get(kind)?.label ?? kind;
}

/** The status-bar / dialog name of a wall. */
export function wallTitle(w: Wall | undefined): string {
  if (!w) return 'Wall';
  if (w.curve) return w.kind === 'railing' ? 'Curved Railing' : `Curved ${kindLabel(w.kind)}`;
  if (w.pony && (!w.kind || w.kind === 'wall')) return 'Pony Wall';
  return kindLabel(w.kind);
}

export function kindOptions(): { value: string; label: string }[] {
  const kinds = [{ value: 'wall', label: 'Wall' }, ...wallKinds.all().map((k) => ({ value: k.id, label: k.label }))];
  return kinds.filter((k, i) => kinds.findIndex((q) => q.value === k.value) === i);
}

/** A length dimension alongside segment a-b, offset to the wall's left by `thickness / 2 + 18px`. */
export function lengthDimension(app: App, d: DrawingBuilder, a: Vec2, b: Vec2, thickness: number): void {
  if (dist(a, b) < 1) return;
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const n = perp(norm(sub(b, a)));
  const off = thickness / 2 + 18 * px;
  const sa = add(a, scale(n, off));
  const sb = add(b, scale(n, off));
  d.line(sa, sb, { color: PREVIEW });
  for (const s of [sa, sb]) d.line(add(s, scale(n, -5 * px)), add(s, scale(n, 5 * px)), { color: PREVIEW });
  d.text(scale(add(sa, sb), 0.5), formatLength(dist(a, b)), { px: 12, bold: true, color: PREVIEW, bg: 'rgba(255,255,255,0.92)' });
}

/** Chief's hold keys while drawing or dragging [M p.195]: Ctrl = unrestricted, Shift = 45°/90° only (see holdAngles in core/editor2d). */
export function drawSnap(e: ToolPointer): { free: boolean; angleStep?: number } {
  return { free: e.ctrl, angleStep: e.shift ? Math.PI / 4 : undefined };
}

/**
 * Snap options for drawing (or dragging) walls: Chief's hold keys
 * (drawSnap), Allowed Angles before Object Snaps ("Always Snap Walls On
 * Allowed Angles"), and wall ends that join another wall's end or centerline
 * within the join distance, even with Object Snaps off (Connecting Walls >
 * Wall Snapping: the larger wall's thickness). The editor reads preferAngle
 * and joinDistance (core/editor2d snap).
 */
export type WallSnapOptions = SnapOptions & { preferAngle?: boolean; joinDistance?: number };

export function wallSnapOptions(e: ToolPointer, from: Vec2 | null, thickness: number): WallSnapOptions {
  return { from, ...drawSnap(e), preferAngle: true, joinDistance: Math.max(thickness, 1) };
}

/** Settings a wall tool remembers for the walls it draws (null = the plan / kind default). */
export interface NewWallSettings {
  thickness: number | null;
  height: number | null;
  kind: string;
  /** Use the plan's interior wall thickness by default. */
  interior: boolean;
  /** The plan's default Wall Type the tool draws with (features/wall-types resolves it). */
  wallType?: 'exterior' | 'interior';
}

/** Settings of the Straight Exterior Wall tool (shared with Rectangular Room and Curved Exterior Wall). */
export const exteriorSettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: false, wallType: 'exterior' };
/** Settings of the Straight Interior Wall tool (shared with Curved Interior Wall). */
export const interiorSettings: NewWallSettings = { thickness: null, height: null, kind: 'wall', interior: true, wallType: 'interior' };

/**
 * The Wall Type of the walls a tool draws. Chief: "The only difference
 * between the Exterior and Interior Wall Tools is the Wall Type used"; where
 * a wall stands makes it exterior or interior, but never changes its type.
 * So a wall keeps the tool's default type wherever it is drawn (`typeAuto`,
 * which features/wall-types resolves). A thickness typed for the tool gives
 * the wall a type of its own sized to it instead (no `typeAuto`).
 */
export function toolWallType(set: NewWallSettings, kind: string): Partial<Wall> {
  return set.wallType && kind === 'wall' && set.thickness == null ? { typeAuto: set.wallType } : {};
}

/** Thickness of a new wall: typed value, else the kind's default, else the plan's exterior/interior default. */
export function wallThickness(app: App, kind: string, set: NewWallSettings): number {
  const s = app.store.data.settings;
  return set.thickness ?? wallKinds.get(kind)?.defaults?.thickness ?? (set.interior ? s.interiorWallThickness : s.exteriorWallThickness);
}

/** Height of a new wall: typed value, else the kind's default, else the current floor's ceiling height (Floor Defaults). */
export function wallHeight(app: App, kind: string, set: NewWallSettings): number {
  return set.height ?? wallKinds.get(kind)?.defaults?.height ?? app.level().height;
}

/**
 * Shortest wall a tool commits: shorter "walls" come from two clicks a pixel
 * apart (or a snap that rounded each click differently) and are never meant.
 * Half the wall's thickness, at least 4 screen pixels and 1".
 */
export function minWallLength(app: App, thickness: number): number {
  return Math.max(1, thickness / 2, 4 / Math.max(app.editor.zoom, 0.01));
}
