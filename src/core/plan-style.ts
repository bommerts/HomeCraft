// Chief Architect's default plan look, applied to the display list after the
// drawers ran (so features keep drawing as before and every output -- screen,
// layout sheets, print, image/PDF/DXF export -- gets the same look):
//
// - Walls: no solid poché. Each wall is white "paper" with a solid black
//   outline round the outside of the joined walls (joins between walls do not
//   show a line), and the wall-type layer lines in thin black on top. Doors
//   and windows leave the wall open between their jambs. "Wall fill: solid"
//   keeps the old dark fill.
// - Wall layer lines 0.5 px black, layer hatches dark grey; the line across
//   a wall at a break between two walls in line 1 px black.
// - Rooms: no fill (a room type may still set one).
// - Room labels and room dimensions black; door swings 0.5 px solid.
//
// Pure: no DOM, unit-tested.

import type { Prim, PolyPrim } from './drawing';
import { parseColor, luminance } from './view-colors';

export const INK = '#000000';
export const PAPER = '#ffffff';
/** The stock fills and lines this pass replaces (colours the core features draw with). */
export const STOCK = {
  roomFill: 'rgba(214, 196, 160, 0.28)',
  layerLine: 'rgba(236, 232, 222, 0.8)',
  layerHatch: 'rgba(236, 232, 222, 0.5)',
};

export interface PlanStyleOptions {
  /** Drawing for print/export: one outlined polygon per wall piece (clean CAD output). */
  print?: boolean;
  /** 'solid' keeps the dark wall fill (Fill Wall Layers on); default 'none'. */
  wallFill?: 'none' | 'solid';
}

const sameColor = (a: string | undefined, b: string): boolean => !!a && a.replace(/\s+/g, '') === b.replace(/\s+/g, '');

/** A dark, opaque fill: the stock wall poché (any feature's solid dark wall fill). */
function isPoche(fill: string | undefined): boolean {
  if (!fill) return false;
  const c = parseColor(fill);
  return !!c && c.a > 0.9 && luminance(c) < 0.12;
}

const isWallPiece = (p: Prim): p is PolyPrim => p.k === 'poly' && p.layer === 'walls' && !!p.closed && !p.stroke && isPoche(p.fill);

/** Apply Chief's default plan look to a display list (returns a new array; prims are copied when changed). */
export function applyPlanStyle(prims: Prim[], opts: PlanStyleOptions = {}): Prim[] {
  const out: Prim[] = [];
  const solid = opts.wallFill === 'solid';
  // Wall pieces are drawn in two passes at the place of the first one: all
  // outlines (2 px, so 1 px shows outside), then all white fills, which cover
  // the inner half of every outline and the lines where walls join.
  const pieces: PolyPrim[] = [];
  let wallAt = -1;
  for (const p of prims) {
    if (!solid && isWallPiece(p)) {
      if (wallAt < 0) wallAt = out.length;
      pieces.push(p);
      continue;
    }
    out.push(restyle(p));
  }
  if (pieces.length) {
    const passes: Prim[] = opts.print
      ? pieces.map((p) => ({ ...p, fill: PAPER, stroke: { color: INK, width: 1 } }))
      : [...pieces.map((p) => ({ ...p, fill: undefined, stroke: { color: INK, width: 2 } })), ...pieces.map((p) => ({ ...p, fill: PAPER }))];
    out.splice(wallAt, 0, ...passes);
  }
  return out;
}

function restyle(p: Prim): Prim {
  switch (p.layer) {
    case 'walls':
      // A wall break's line across the wall: black, as the walls' outlines.
      if (p.k === 'poly' && !p.closed && p.stroke && sameColor(p.stroke.color, STOCK.layerLine)) return { ...p, stroke: { ...p.stroke, color: INK } };
      return p;
    case 'rooms':
      if (p.k === 'poly' && sameColor(p.fill, STOCK.roomFill)) return { ...p, fill: undefined };
      return p;
    case 'wall-layers':
      if (p.k === 'poly') {
        if (p.stroke && sameColor(p.stroke.color, STOCK.layerLine)) return { ...p, stroke: { ...p.stroke, color: INK, width: 0.5 } };
        if (p.hatch && sameColor(p.hatch.color, STOCK.layerHatch)) return { ...p, hatch: { ...p.hatch, color: '#4a4a4a' } };
      }
      return p;
    case 'room-labels':
    case 'room-dims':
      if (p.k === 'text') return { ...p, color: INK };
      return p;
    case 'doors':
    case 'windows':
      if (p.k === 'arc' && p.stroke) return { ...p, stroke: { ...p.stroke, color: darkOrInk(p.stroke.color), width: 0.5, dash: undefined } };
      if (p.k === 'poly' && p.stroke) return { ...p, stroke: { ...p.stroke, color: darkOrInk(p.stroke.color) } };
      return p;
    default:
      return p;
  }
}

/** Near-black line colours become pure black ink; coloured lines are kept. */
function darkOrInk(c: string): string {
  const p = parseColor(c);
  return p && luminance(p) < 0.05 ? INK : c;
}
