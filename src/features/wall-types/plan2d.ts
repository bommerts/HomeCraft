// Plan drawing of wall layers: thin lines between the layers of each typed
// wall and hatches in masonry/concrete/stone layers, clipped to the solid
// parts of the wall (door and window gaps stay empty) and broken where other
// walls tee into it, as at the joint of the wall split there. Pony walls
// show their lower wall type dashed.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { computeWallOutlines, POINT_EPS, polygonArea, type Vec2, type WallOutline } from '../../core/geometry';
import type { Level, PlanData, Wall } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { clipBand, clipHalfPlane, frameOf, gapsOf, lineInPolygon, solidPieces } from './clip';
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
  const openingsByWall = new Map<string, ReturnType<typeof app.store.openingsOn>>();
  for (const o of app.store.openingsOn(level.id)) {
    let list = openingsByWall.get(o.wallId);
    if (!list) openingsByWall.set(o.wallId, (list = []));
    list.push(o);
  }
  const px = 1 / Math.max(opts.zoom, 1e-3);
  let lowers: Map<string, WallOutline> | null = null;
  d.with({ layer: 'wall-layers', ref: null }, () => {
    for (const w of walls) {
      const t = findType(data, w.typeId);
      const outline = outlines.get(w.id);
      if (!t || !outline || !isLayeredWall(w) || typeThickness(t) <= 0) continue;
      const own = openingsByWall.get(w.id) ?? [];
      const { u, n, L } = frameOf(w);
      const tees = teeCuts(app, w, w.thickness / 2, (stem) => stem.thickness / 2);
      const pieces = solidPieces(w, outline, gapsOf(L, own));
      const bands = layerBands(w, t);
      // Wall direction as a screen angle (counter-clockwise, y up) for hatches that follow the wall.
      const wallDeg = (Math.atan2(-u.y, u.x) * 180) / Math.PI;
      for (const b of bands) {
        const h = layerHatch(b.layer);
        if (!h) continue;
        for (const p of pieces) {
          const poly = clipBand(p.poly, w.a, n, b.o0, b.o1);
          for (const part of poly.length ? cutPolygon(poly, w, tees) : []) {
            d.polygon(part, { hatch: { spacing: h.spacing, angle: wallDeg + h.angle, color: HATCH, cross: h.cross } });
          }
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
          for (const [s0, s1] of cutRanges(lineInPolygon(p.poly, w.a, u, n, c.o), tees, c.o)) {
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

/**
 * The part of a wall the joint takes where walls tee into it (Chief keeps
 * it whole there), as the ends of the wall split there meet them: on each
 * face, along the wall from end a, where the walls teeing in on that side
 * cover it (just the T on a side with none); between the faces (`h` either
 * side of the wall's line), the straight lines joining those.
 */
interface TeeCut {
  h: number;
  left: [number, number];
  right: [number, number];
}

/** The joints where walls tee into w, for faces `h` either side of its line, each wall teeing in `halfOf` thick either side of its own. */
function teeCuts(app: App, w: Wall, h: number, halfOf: (stem: Wall) => number): TeeCut[] {
  const stems = app.store.teeStems(w.levelId).get(w.id) ?? [];
  if (!stems.length) return [];
  const { u, n } = frameOf(w);
  const out: (TeeCut & { s: number; sides: Set<string> })[] = [];
  for (const t of stems) {
    const stem = app.store.wall(t.stemId);
    if (!stem) continue;
    // Where the faces of the wall teeing in cross this wall's face on their side (rooms/faces.ts stemCover).
    const far = t.stemEnd === 'a' ? stem.b : stem.a;
    const len = Math.hypot(far.x - t.p.x, far.y - t.p.y) || 1;
    const v = { x: (far.x - t.p.x) / len, y: (far.y - t.p.y) / len };
    const cos = v.x * u.x + v.y * u.y;
    const sin = (t.side === 'left' ? 1 : -1) * (v.x * n.x + v.y * n.y);
    const half = halfOf(stem);
    const s = Math.max(sin, 0.1);
    const mid = sin > 1e-3 ? t.s + (h * cos) / s : t.s;
    const k = sin > 1e-3 ? 1 / s : 1;
    const cover: [number, number] = [mid - half * k, mid + half * k];
    let cut = out.find((c) => Math.abs(c.s - t.s) < POINT_EPS);
    if (!cut) out.push((cut = { s: t.s, h, left: [t.s, t.s], right: [t.s, t.s], sides: new Set() }));
    const prev = cut[t.side];
    cut[t.side] = cut.sides.has(t.side) ? [Math.min(prev[0], cover[0]), Math.max(prev[1], cover[1])] : cover;
    cut.sides.add(t.side);
  }
  return out;
}

/** The range along the wall a joint takes on the line `o` off the wall's line (null: none). */
function cutAt(c: TeeCut, o: number): [number, number] | null {
  if (c.h <= 0 || o < -c.h - 1e-6 || o > c.h + 1e-6) return null;
  const f = Math.min(1, Math.max(0, (o + c.h) / (2 * c.h)));
  return [c.right[0] + (c.left[0] - c.right[0]) * f, c.right[1] + (c.left[1] - c.right[1]) * f];
}

/** Ranges along a wall on the line `o` off its line, less what the joints at its T's take. */
function cutRanges(ranges: [number, number][], cuts: TeeCut[], o: number): [number, number][] {
  let out = ranges;
  for (const c of cuts) {
    const x = cutAt(c, o);
    if (!x) continue;
    out = out.flatMap(([s0, s1]): [number, number][] => {
      if (x[1] <= s0 || x[0] >= s1) return [[s0, s1]];
      const parts: [number, number][] = [
        [s0, x[0]],
        [x[1], s1],
      ];
      return parts.filter(([p, q]) => q - p > 1e-3);
    });
  }
  return out;
}

/** A polygon between a wall's faces, less what the joints at its T's take: its parts before and after each. */
function cutPolygon(poly: Vec2[], w: Wall, cuts: TeeCut[]): Vec2[][] {
  const { u, at } = frameOf(w);
  let out = [poly];
  for (const c of cuts) {
    // The joint's edges, each from the right face to the left: what lies back along the wall from the first, and on from the second.
    const edges: [Vec2, Vec2, number][] = [
      [at(c.right[0], -c.h), at(c.left[0], c.h), -1],
      [at(c.right[1], -c.h), at(c.left[1], c.h), 1],
    ];
    out = out.flatMap((p) =>
      edges
        .map(([a, b, dir]) => {
          let normal = { x: a.y - b.y, y: b.x - a.x };
          if ((normal.x * u.x + normal.y * u.y) * dir < 0) normal = { x: -normal.x, y: -normal.y };
          return clipHalfPlane(p, a, normal, 0);
        })
        .filter((q) => q.length >= 3 && Math.abs(polygonArea(q)) > 1e-4),
    );
  }
  return out;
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
  const tees = teeCuts(app, w, cover / 2, (stem) => coverThickness(data, stem) / 2);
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
      for (const [s0, s1] of cutRanges(lineInPolygon(poly, w.a, u, n, o), tees, o)) {
        d.line(pointAt(w, u, n, s0, o), pointAt(w, u, n, s1, o), { color: PONY_LINE, width: 1, dash: [5, 3] });
      }
    }
  }
}
