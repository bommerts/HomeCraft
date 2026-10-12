// Plan drawing of wall layers: thin lines between the layers of each typed
// wall and hatches in masonry/concrete/stone layers, clipped to the solid
// parts of the wall (door and window gaps stay empty). Pony walls show
// their lower wall type dashed.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { computeWallOutlines, type WallOutline } from '../../core/geometry';
import type { Level, PlanData, Wall } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { clipBand, frameOf, gapsOf, lineInPolygon, solidPieces } from './clip';
import { layerHatch } from './library';
import { findType, isLayeredWall, layerBands, ponyBand, typeThickness } from './logic';

/** Layer lines sit on the dark wall fill. */
const LAYER_LINE = 'rgba(236, 232, 222, 0.8)';
const HATCH = 'rgba(236, 232, 222, 0.5)';
/** Dashed lower part of pony walls: readable both on the wall fill and on the paper. */
const PONY_LINE = '#8e8a80';
/** Lines closer than this many screen pixels to a face or another line are left out. */
const MIN_GAP_PX = 1.4;

/** Pony walls' lower parts may be thicker than the wall: outlines of the walls with those parts' widths. */
export function lowerOutlines(d: PlanData, walls: Wall[]): Map<string, WallOutline> {
  return computeWallOutlines(walls.map((w) => ({ ...w, thickness: coverThickness(d, w) })));
}

/** Width centred on the wall's line that covers both the wall and (for pony walls) its lower part. */
export function coverThickness(d: PlanData, w: Wall): number {
  const lower = w.pony && findType(d, w.pony.lowerTypeId);
  if (!lower || !findType(d, w.typeId)) return w.thickness;
  const b = ponyBand(w, lower, findType(d, w.typeId));
  return Math.max(w.thickness, 2 * Math.max(-b.lo, b.hi));
}

export function drawWallLayers(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  const data = app.store.data;
  if (!data.wallTypes?.length) return;
  const walls = app.store.wallsOn(level.id);
  const outlines = app.store.outlines(level.id);
  const openings = app.store.openingsOn(level.id);
  const px = 1 / Math.max(opts.zoom, 1e-3);
  let lowers: Map<string, WallOutline> | null = null;
  d.with({ layer: 'wall-layers', ref: null }, () => {
    for (const w of walls) {
      const t = findType(data, w.typeId);
      const outline = outlines.get(w.id);
      if (!t || !outline || !isLayeredWall(w) || typeThickness(t) <= 0) continue;
      const own = openings.filter((o) => o.wallId === w.id);
      const { u, n, L } = frameOf(w);
      const pieces = solidPieces(w, outline, gapsOf(L, own));
      const bands = layerBands(w, t);
      // Wall direction as a screen angle (counter-clockwise, y up) for hatches that follow the wall.
      const wallDeg = (Math.atan2(-u.y, u.x) * 180) / Math.PI;
      for (const b of bands) {
        const h = layerHatch(b.layer);
        if (!h) continue;
        for (const p of pieces) {
          const poly = clipBand(p.poly, w.a, n, b.o0, b.o1);
          if (poly.length) d.polygon(poly, { hatch: { spacing: h.spacing, angle: wallDeg + h.angle, color: HATCH, cross: h.cross } });
        }
      }
      // Lines between layers: the main layer's faces first, then the rest where there is room on screen.
      const faces = [w.thickness / 2, -w.thickness / 2];
      const candidates = bands.slice(1).map((b) => ({ o: b.o0, main: b.index === t.main || b.index - 1 === t.main }));
      candidates.sort((p, q) => Number(q.main) - Number(p.main));
      const drawn: number[] = [];
      for (const c of candidates) {
        if ([...faces, ...drawn].some((o) => Math.abs(o - c.o) < MIN_GAP_PX * px)) continue;
        drawn.push(c.o);
        for (const p of pieces) {
          for (const [s0, s1] of lineInPolygon(p.poly, w.a, u, n, c.o)) {
            d.line(pointAt(w, u, n, s0, c.o), pointAt(w, u, n, s1, c.o), { color: LAYER_LINE, width: 0.75 });
          }
        }
      }
      if (w.pony) {
        lowers ??= lowerOutlines(data, walls);
        drawPonyLower(app, d, w, lowers.get(w.id), own, px);
      }
    }
  });
}

function pointAt(w: Wall, u: { x: number; y: number }, n: { x: number; y: number }, s: number, o: number): { x: number; y: number } {
  return { x: w.a.x + u.x * s + n.x * o, y: w.a.y + u.y * s + n.y * o };
}

/** The lower wall type of a pony wall, dashed: its faces and layer lines where they differ from the upper wall's. */
function drawPonyLower(app: App, d: DrawingBuilder, w: Wall, outline: WallOutline | undefined, own: { offset: number; width: number; sill: number }[], px: number): void {
  const data = app.store.data;
  const upper = findType(data, w.typeId);
  const lower = w.pony && findType(data, w.pony.lowerTypeId);
  if (!upper || !lower || !outline || !w.pony) return;
  const band = ponyBand(w, lower, upper);
  const cover = coverThickness(data, w);
  const { u, n, L } = frameOf(w);
  // Doors and low windows cut the lower part; windows above the split do not.
  const cut = own.filter((o) => o.sill < w.pony!.height);
  const pieces = solidPieces({ a: w.a, b: w.b, thickness: cover }, outline, gapsOf(L, cut));
  const upperLines = [w.thickness / 2, -w.thickness / 2, ...layerBands(w, upper).map((b) => b.o0)];
  const lowerBands = layerBands({ thickness: typeThickness(lower), reverseLayers: w.reverseLayers }, lower, band.faceAt);
  const offsets = [...lowerBands.map((b) => b.o0), lowerBands.length ? lowerBands[lowerBands.length - 1].o1 : band.lo];
  const drawn: number[] = [];
  for (const o of offsets) {
    if (upperLines.some((q) => Math.abs(q - o) < 0.02)) continue;
    if (drawn.some((q) => Math.abs(q - o) < MIN_GAP_PX * px)) continue;
    drawn.push(o);
    for (const p of pieces) {
      const poly = clipBand(p.poly, w.a, n, band.lo - 0.01, band.hi + 0.01);
      if (!poly.length) continue;
      for (const [s0, s1] of lineInPolygon(poly, w.a, u, n, o)) {
        d.line(pointAt(w, u, n, s0, o), pointAt(w, u, n, s1, o), { color: PONY_LINE, width: 1, dash: [5, 3] });
      }
    }
  }
}
