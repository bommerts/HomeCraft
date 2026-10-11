// Materials list for foundations (category "Foundation"): concrete for
// footings, walls and slabs, rebar, anchor bolts, sill plates, gravel, vapor
// barrier, vents, and piers / posts / beams. Pure (works on PlanData).

import { dist, polygonArea, type Vec2 } from '../../core/geometry';
import { wallLength, type PlanData } from '../../core/model';
import type { EstimateLine } from '../../core/registry';
import { classifyRooms, footprintLoops, foundationSegments, pierLayout } from './generate';
import { BEAM_WIDTH, PIER_EMBED, SILL_HEIGHT, firstFloor, foundationLevel, foundationOf } from './model';

const CU_IN_PER_CY = 46656;
const cy = (cubicInches: number): number => Math.ceil((cubicInches / CU_IN_PER_CY) * 10) / 10;
const sf = (squareInches: number): number => Math.ceil(squareInches / 144);
const lf = (inches: number): number => Math.ceil(inches / 12);
const perimeter = (p: Vec2[]): number => p.reduce((s, q, i) => s + dist(q, p[(i + 1) % p.length]), 0);

export function foundationEstimate(d: PlanData): EstimateLine[] {
  const out: EstimateLine[] = [];
  const f = foundationOf(d);
  const line = (item: string, code: string, qty: number, unit: EstimateLine['unit'], unitCost: number, notes?: string): void => {
    if (qty > 0) out.push({ category: 'Foundation', item, code, qty, unit, unitCost, notes });
  };
  // Walls of kind 'foundation' on any level (generated or drawn).
  let footing = 0;
  let wallConcrete = 0;
  let rebar = 0;
  let sillLen = 0;
  let bolts = 0;
  let wallLen = 0;
  for (const w of d.walls) {
    if (w.kind !== 'foundation') continue;
    const level = d.levels.find((l) => l.id === w.levelId);
    const L = wallLength(w);
    const fw = w.footingWidth ?? f.footingWidth;
    const fd = w.footingDepth ?? f.footingDepth;
    const carriesFloor = !!level && w.height >= level.height - 0.01 && d.levels.indexOf(level) < d.levels.length - 1;
    const sill = f.sillPlate && carriesFloor ? SILL_HEIGHT : 0;
    const h = Math.max(0, w.height - sill);
    wallLen += L;
    footing += L * fw * fd;
    wallConcrete += L * w.thickness * h;
    // Two continuous bars in the footing, horizontal bars every 24", verticals every 48".
    rebar += 2 * L + Math.max(1, Math.ceil(h / 24)) * L + (L / 48 + 1) * h;
    if (sill) {
      sillLen += L;
      // 1/2" anchor bolts at 6' on centre and within 12" of each end.
      bolts += Math.ceil((L - 24) / 72) + 1;
    }
  }
  if (footing) line(`Concrete, wall footings (${f.footingWidth}" x ${f.footingDepth}")`, 'concrete-footing', cy(footing), 'cy', 165, `${lf(wallLen)} lf of footing`);
  if (wallConcrete) line('Concrete, foundation walls', 'concrete-wall', cy(wallConcrete), 'cy', 175, `${lf(wallLen)} lf of wall`);

  const floor1 = firstFloor(d);
  const level = foundationLevel(d);
  if (f.built && floor1) {
    const rooms = classifyRooms(d, floor1.id);
    const garageArea = rooms.filter((r) => r.side === 'garage').reduce((s, r) => s + Math.abs(polygonArea(r.inner)), 0);
    let slabArea = garageArea;
    let edgeConcrete = 0;
    let slabPerimeter = 0;
    let crawlArea = 0;
    if (f.type === 'slab') {
      const loops = footprintLoops(d, floor1.id, 0, rooms);
      const area = loops.reduce((s, p) => s + Math.abs(polygonArea(p)), 0);
      slabArea = area;
      slabPerimeter = loops.reduce((s, p) => s + perimeter(p), 0);
      edgeConcrete = slabPerimeter * f.footingWidth * Math.max(0, f.slabEdgeDepth - f.slabThickness);
    } else if (level) {
      for (const r of classifyRooms(d, level.id)) {
        const tag = d.roomTags.find((t) => t.id === r.tagId);
        const a = Math.abs(polygonArea(r.inner));
        if (tag?.name === 'Garage Slab') continue;
        if (f.type === 'basement') slabArea += a;
        else crawlArea += a;
      }
    }
    if (slabArea) line(`Concrete, slab (${f.slabThickness}")`, 'concrete-slab', cy(slabArea * f.slabThickness), 'cy', 150, `${sf(slabArea)} sf`);
    if (edgeConcrete) line('Concrete, thickened slab edge', 'concrete-slab-edge', cy(edgeConcrete), 'cy', 165, `${lf(slabPerimeter)} lf`);
    if (slabPerimeter) rebar += 2 * slabPerimeter;
    if (slabArea) {
      line('Gravel base under slab (4")', 'gravel-base', cy(slabArea * 4), 'cy', 48);
      line('Welded wire mesh, 6x6 W1.4', 'wire-mesh', sf(slabArea * 1.1), 'sf', 0.32);
    }
    const barrier = slabArea + crawlArea;
    if (barrier) line('Vapor barrier, 6 mil poly', 'vapor-barrier-6mil', sf(barrier * 1.1), 'sf', 0.18, crawlArea ? `${sf(crawlArea)} sf of crawlspace floor` : undefined);
    if (f.type === 'crawlspace' && f.vents && level) {
      let vents = 0;
      for (const w of d.walls) if (w.levelId === level.id && w.foundationAuto && wallLength(w) >= 60) vents += Math.max(1, Math.floor(wallLength(w) / 120));
      // Only the exterior walls get vents; separators between garage and house are few.
      line('Foundation vent, 8" x 16"', 'foundation-vent', vents, 'ea', 18);
    }
    if (f.type === 'piers' && level) {
      const lines = foundationSegments(d, floor1.id, BEAM_WIDTH, { rooms });
      const layout = pierLayout(lines, footprintLoops(d, floor1.id, 0, rooms), f.pierSpacing, BEAM_WIDTH);
      const n = layout.piers.length;
      const pad = Math.max(24, Math.round(f.pierDiameter * 2));
      // Piers run from the pad up to 8" above grade (12" above the pad).
      const pierLen = PIER_EMBED + 8;
      const pierConcrete = n * (pad * pad * f.footingDepth + Math.PI * (f.pierDiameter / 2) ** 2 * pierLen);
      const beamLen = layout.beams.reduce((s, b) => s + dist(b.a, b.b), 0);
      line('Concrete, piers and pads', 'concrete-pier', cy(pierConcrete), 'cy', 175, `${n} piers on ${pad}" x ${pad}" pads`);
      line(`Pier form tube, ${f.pierDiameter}"`, 'pier-form', n, 'ea', 22);
      line('Post, 6x6 treated', 'post-pt-6x6', n, 'ea', 38);
      line('Beam, 3-ply 2x10 treated', 'beam-pt-3-2x10', lf(beamLen), 'lf', 9.5);
      rebar += n * 4 * pad;
    }
  }
  if (rebar) line('Rebar #4 (1/2")', 'rebar-4', lf(rebar * 1.1), 'lf', 0.85, 'Includes 10% for laps');
  if (bolts) line('Anchor bolt 1/2" x 10" with nut and washer', 'anchor-bolt', bolts, 'ea', 2.75);
  if (sillLen) {
    line('Sill plate, treated 2x6', 'sill-pt-2x6', lf(sillLen * 1.05), 'lf', 1.85);
    line('Sill seal gasket', 'sill-gasket', lf(sillLen), 'lf', 0.3);
  }
  return out;
}
