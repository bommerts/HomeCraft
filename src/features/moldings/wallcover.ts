// Room wall coverings (Chief Architect's WALL COVERING panel [M p.434–435,
// p.474]): bands of wainscot, tile or paneling applied to every wall of a
// room, positioned by Floor To Bottom and Height (or Top To Ceiling), broken
// at doors and windows they would cross. Data and geometry; no DOM.

import type { Vec2 } from '../../core/geometry';
import type { RoomTag } from '../../core/model';

export interface WallCovering {
  /** Material of the covering. */
  material: string;
  /** Floor To Bottom. */
  bottom: number;
  /** Height of the band; absent = up to the ceiling (less `toCeiling`). */
  height?: number;
  /** Top To Ceiling when the band runs to the ceiling. */
  toCeiling?: number;
  /** Thickness off the wall face. */
  thickness?: number;
  /** Shown in the list ("Wainscot", "Tile"). */
  name?: string;
}

declare module '../../core/model' {
  interface RoomTag {
    /** Wall coverings on every wall of the room. */
    wallCoverings?: WallCovering[];
  }
}

export const COVERING_THICKNESS = 0.375;

/** Presets offered by Add New. */
export const COVERING_PRESETS: { id: string; label: string; covering: WallCovering }[] = [
  { id: 'wainscot', label: 'Wainscot Paneling (36")', covering: { name: 'Wainscot', material: 'wood-cedar', bottom: 0, height: 36, thickness: 0.5 } },
  { id: 'beadboard', label: 'Beadboard (42")', covering: { name: 'Beadboard', material: 'paint-white', bottom: 0, height: 42, thickness: 0.375 } },
  { id: 'tile-wainscot', label: 'Tile Wainscot (48")', covering: { name: 'Tile', material: 'tile-white-12', bottom: 0, height: 48, thickness: 0.375 } },
  { id: 'tile-full', label: 'Tile, Floor to Ceiling', covering: { name: 'Tile', material: 'tile-white-12', bottom: 0, thickness: 0.375 } },
  { id: 'backsplash', label: 'Backsplash Band (36"–54")', covering: { name: 'Backsplash', material: 'tile-white-12', bottom: 36, height: 18, thickness: 0.375 } },
];

/** A room's coverings with sane values. */
export function roomCoverings(tag: Pick<RoomTag, 'wallCoverings'> | undefined): WallCovering[] {
  const list = tag?.wallCoverings;
  if (!Array.isArray(list)) return [];
  return list
    .filter((c) => c && typeof c.material === 'string')
    .map((c) => ({
      ...c,
      bottom: Number.isFinite(c.bottom) ? Math.max(0, c.bottom) : 0,
      height: c.height !== undefined && Number.isFinite(c.height) && c.height > 0 ? c.height : undefined,
      toCeiling: c.toCeiling !== undefined && Number.isFinite(c.toCeiling) ? Math.max(0, c.toCeiling) : undefined,
      thickness: c.thickness !== undefined && Number.isFinite(c.thickness) && c.thickness > 0 ? c.thickness : COVERING_THICKNESS,
    }));
}

/** The band [y0, y1] a covering occupies above the room's floor, for a room `ceiling` high (above its floor). */
export function coveringBand(c: WallCovering, ceiling: number): { y0: number; y1: number } | null {
  const y0 = Math.max(0, c.bottom);
  const y1 = c.height !== undefined ? Math.min(ceiling, y0 + c.height) : ceiling - (c.toCeiling ?? 0);
  return y1 - y0 > 0.05 ? { y0, y1 } : null;
}

/** The rectangle profile a covering sweeps (x out from the wall, y up from its bottom). */
export function coveringOutline(c: WallCovering, height: number): Vec2[] {
  const t = c.thickness ?? COVERING_THICKNESS;
  return [
    { x: 0, y: 0 },
    { x: t, y: 0 },
    { x: t, y: height },
    { x: 0, y: height },
  ];
}
