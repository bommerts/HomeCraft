// The model-facing side of locating: which walls are exterior where (and
// which side faces out), the Locate settings of each dimension tool, and
// building a new dimension string from what a line drawn from S to E
// locates.

import type { App } from '../../core/app';
import { dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanStore } from '../../core/model';
import { anchorWorld, dimStyleOf } from './data';
import { locateAlong, type ExteriorSide, type LocateInput, type Located } from './locate';
import type { DimExt, DimKind, Dimension, DimStyle, DimTool, LocateSettings, LocateTool } from './types';

let cache: { store: object; rev: number; level: string; input: LocateInput } | null = null;

/** Exterior walls of a level: the exterior stretches of each and the side of each that faces outside. */
export function exteriorSides(store: Pick<PlanStore, 'exteriorStretches'>, levelId: string): Map<string, ExteriorSide[]> {
  const out = new Map<string, ExteriorSide[]>();
  for (const [id, list] of store.exteriorStretches(levelId)) out.set(id, list.map((st) => ({ s0: st.s0, s1: st.s1, side: st.outside === 'left' ? 1 : -1 })));
  return out;
}

export function locateInput(app: App, levelId = app.levelId): LocateInput {
  const rev = app.store.revision;
  if (cache && cache.store === app.store && cache.rev === rev && cache.level === levelId) return cache.input;
  const input = { world: anchorWorld(app, levelId), exterior: exteriorSides(app.store, levelId) };
  cache = { store: app.store, rev, level: levelId, input };
  return input;
}

/** Which Locate panel a dimension tool uses. */
export function locateKey(tool: DimTool | undefined): LocateTool {
  switch (tool) {
    case 'end':
    case 'p2p':
      return 'end';
    case 'centerline':
      return 'centerline';
    case 'interior':
      return 'interior';
    case 'auto-exterior':
      return 'autoExterior';
    case 'auto-room':
      return 'autoRoom';
    default:
      return 'manual';
  }
}

export function locateSettings(style: DimStyle, tool: DimTool | undefined): LocateSettings {
  return style.locate[locateKey(tool)];
}

/** The kind (and direction) of a dimension measuring along u. */
export function kindFor(u: Vec2): { kind: DimKind; dir?: number } {
  if (Math.abs(u.y) < 1e-6) return { kind: 'horizontal' };
  if (Math.abs(u.x) < 1e-6) return { kind: 'vertical' };
  let a = Math.atan2(u.y, u.x);
  // Measure left to right (or downward) so the line keeps a stable offset sign.
  if (Math.cos(a) < -1e-9 || (Math.abs(Math.cos(a)) <= 1e-9 && Math.sin(a) < 0)) a += Math.PI;
  return { kind: 'linear', dir: Math.round(Math.atan2(Math.sin(a), Math.cos(a)) * 1e6) / 1e6 };
}

/**
 * A new dimension string from located points, with its line through `lineAt`.
 * `marks` center extensions (Centerline dimensions).
 */
export function dimFromLocated(levelId: string, located: Located[], u: Vec2, lineAt: Vec2, tool: DimTool, opts: { centers?: boolean; wallWidths?: boolean; running?: boolean } = {}): Omit<Dimension, 'id'> | null {
  if (located.length < 2) return null;
  const { kind, dir } = kindFor(u);
  const a = located[0].p;
  const b = located[located.length - 1].p;
  const axisDir = dir !== undefined ? { x: Math.cos(dir), y: Math.sin(dir) } : kind === 'horizontal' ? { x: 1, y: 0 } : { x: 0, y: 1 };
  const n = perp(axisDir);
  const dim: Omit<Dimension, 'id'> = { levelId, kind, a: { ...a }, b: { ...b }, offset: Math.round((dot(lineAt, n) - dot(a, n)) * 1000) / 1000, tool };
  if (dir !== undefined) dim.dir = dir;
  if (located.length > 2) dim.mid = located.slice(1, -1).map((l) => ({ ...l.p }));
  if (located.some((l) => l.anchor)) dim.anchors = located.map((l) => l.anchor);
  if (opts.centers && located.some((l) => l.center)) dim.exts = located.map((l): DimExt | null => (l.center ? { center: true } : null));
  if (opts.wallWidths === false) dim.wallWidths = false;
  if (opts.running) dim.running = true;
  return dim;
}

/** Everything a dimension tool locates along S -> E on the current floor. */
export function locateWith(app: App, tool: DimTool, S: Vec2, E: Vec2): Located[] {
  const style = dimStyleOf(app.store.data.settings);
  return locateAlong(locateInput(app), S, E, locateSettings(style, tool), style.reach);
}

/** Unit vector from a to b (x axis when they coincide). */
export function dirOf(a: Vec2, b: Vec2): Vec2 {
  const d = sub(b, a);
  const l = Math.hypot(d.x, d.y);
  return l > 1e-9 ? scale(d, 1 / l) : { x: 1, y: 0 };
}
