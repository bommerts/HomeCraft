// Convert placed Chief objects first. Only infer missing geometry from
// corroborating drawing information, and report it separately to the user.
import { add, closestOnSegment, dist, dot, lineIntersect, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { clampOpening, wallDir, type Opening, type PlanData, type PlanStore, type Room } from '../../core/model';
import type { RoofPlane } from '../../core/shared';
import { generateRoofPlanes } from '../roofs/generate';
import { ccw, cleanPolygon, insideOrOn } from '../roofs/poly';
import { roofSettings, verticalThickness } from '../roofs/types';
import { bestFitRisers, makeStair, stairDefaults, type Stair } from '../stairs/model';
import type { ChiefFloor, ParsedChiefPlan } from './parser';

export interface StructureCounts {
  roofPlanes: number;
  stairFlights: number;
  landings: number;
  rebuiltRoofPlanes: number;
  rebuiltStairs: number;
  stairOpenings: number;
}

type ToPlan = (p: Vec2) => Vec2;

function roofPlanes(plan: PlanData, floors: ChiefFloor[], point: ToPlan): RoofPlane[] {
  const planes: RoofPlane[] = [];
  const settings = roofSettings(plan.settings);
  floors.forEach((floor, i) => {
    const level = plan.levels[i];
    for (const roof of floor.roofs) {
      const { start, dir, length } = roof.baseline;
      const baseA = point(start), baseB = point(add(start, scale(dir, length)));
      const up = perp(norm(sub(baseB, baseA)));
      const outline = ccw(roof.outline.map(point));
      const cutouts = roof.holes.map(hole => hole.map(point));
      planes.push({
        id: `chief-roof-${planes.length + 1}`, levelId: level.id, outline, baseA, baseB, up,
        baseHeight: roof.height + level.elevation - (floor.elevation ?? level.elevation),
        pitch: roof.pitch, thickness: verticalThickness(settings.roofThickness, roof.pitch),
        rafterDepth: settings.rafterDepth, framing: settings.roofFraming, auto: false,
        material: roof.pitch < 2 ? settings.lowSlopeMaterial : settings.roofMaterial,
        ...(cutouts.length ? { cutouts } : {}),
      });
    }
  });
  return planes;
}

/** A matched UP/DN pair must occupy opposite ends of a narrow rectangular
 * enclosure. Use the actual wall axis, not the line between the text boxes. */
function stairFromMarks(plan: PlanData, room: Room, up: Vec2, down: Vec2, floor: number, id: string): Stair | undefined {
  const box = cleanPolygon(room.center);
  if (box.length !== 4) return;
  const edges = box.map((p, i) => sub(box[(i + 1) % 4], p));
  const length = (p: Vec2) => Math.hypot(p.x, p.y);
  if (edges.some((e, i) => Math.abs(dot(norm(e), norm(edges[(i + 1) % 4]))) > 0.01)) return;
  let axis = norm(length(edges[0]) > length(edges[1]) ? edges[0] : edges[1]);
  if (dot(axis, sub(down, up)) < 0) axis = scale(axis, -1);
  const across = perp(axis);
  const project = (p: Vec2) => dot(p, axis);
  const side = (p: Vec2) => dot(p, across);
  const start = Math.min(...box.map(project)), end = Math.max(...box.map(project));
  const run = end - start;
  const left = Math.min(...room.inner.map(side)), right = Math.max(...room.inner.map(side));
  const width = right - left;
  if (!(width >= 24 && width <= 96 && run >= width * 1.5 && run <= 480)) return;
  if (project(up) > start + run * 0.4 || project(down) < end - run * 0.4 || Math.abs(side(up) - side(down)) > width / 3) return;
  const rise = plan.levels[floor + 1].elevation - plan.levels[floor].elevation;
  const defaults = stairDefaults(plan);
  const min = Math.ceil(rise / defaults.maxRiser);
  const max = Math.floor(run / defaults.minTread) + 1;
  if (min > max || min < 2) return;
  const risers = Math.min(bestFitRisers(rise, defaults.targetRiser, defaults.maxRiser), max);
  const tread = run / (risers - 1);
  if (tread > 18) return;
  const at = add(scale(axis, start), scale(across, (left + right) / 2));
  const stair = makeStair(plan, 'straight', id, room.levelId, at.x, at.y, Math.atan2(axis.x, -axis.y));
  return { ...stair, width, risers, tread, autoStairwell: true, displayAbove: 'always', reconstructed: true };
}

/** Only open a short, stair-width landing with a room beyond it. Check both
 * ends before changing either wall. An existing passage can serve one end. */
function landingPassages(plan: PlanData, probe: PlanStore, room: Room, stair: Stair, top: Vec2, forward: Vec2): Opening[] | undefined {
  if (room.edges.length !== 4) return;
  // The probe was built before room labels were assigned.
  const tagFor = (r: Room) => plan.roomTags.find(t => t.levelId === r.levelId && pointInPolygon(t.at, r.inner));
  const tag = tagFor(room);
  if (tag && !/\b(stairs?|stairwell|landing|hall|hallway|corridor|bridge)\b/i.test(tag.name ?? '')) return;
  const ends = [];
  for (const edge of room.edges) {
    const wall = probe.wall(edge.wallId);
    if (!wall) return;
    const dir = wallDir(wall);
    const along = Math.abs(dot(dir, forward));
    const existing = plan.openings.filter(o => o.wallId === wall.id &&
      o.offset + o.width / 2 > edge.s0 && o.offset - o.width / 2 < edge.s1);
    if (along > 0.9999) {
      // A side door may be the intended way out.
      if (existing.some(o => o.kind !== 'window') || wall.kind === 'divider') return;
      continue;
    }
    if (along > 0.01 || (wall.kind ?? 'wall') !== 'wall' ||
        plan.wallTypes?.find(t => t.id === wall.typeId)?.use !== 'interior') return;
    const hit = lineIntersect(top, forward, wall.a, dir);
    if (!hit) return;
    const offset = dot(sub(hit, wall.a), dir);
    const span = edge.s1 - edge.s0;
    if (Math.abs(span - stair.width) > 12 || Math.abs(offset - (edge.s0 + edge.s1) / 2) > 4) return;
    ends.push({ wall, edge, existing, offset, distance: dot(sub(hit, top), forward) });
  }
  if (ends.length !== 2) return;
  ends.sort((a, b) => a.distance - b.distance);
  const [near, far] = ends;
  if (Math.abs(near.distance) > near.wall.thickness / 2 + 6 ||
      far.distance < 30 || far.distance > Math.min(120, stair.width * 2.5)) return;
  const span = probe.wallStretches(room.levelId).get(far.wall.id)?.find(e => e.s0 < far.offset && far.offset < e.s1);
  const beyond = far.edge.side === 'left' ? span?.right : span?.left;
  if (!beyond || beyond === room || tagFor(beyond)?.type === 'open-below') return;

  const openings: Opening[] = [];
  let width = stair.width;
  for (const { wall, edge, existing, offset } of ends) {
    if (existing.length) {
      const [o] = existing;
      if (existing.length !== 1 || o.kind === 'window' || o.sill > 0 || o.height < 78) return;
      width = Math.min(width, o.width - 2 * Math.abs(o.offset - offset));
      continue;
    }
    const passage: Opening = {
      id: `${stair.id}-passage-${openings.length + 1}`, wallId: wall.id, kind: 'opening', style: 'opening-wrapped',
      offset, width: stair.width, height: 84, sill: 0,
    };
    // Fit between the actual junctions, even on a wall shared by many
    // rooms. Reduce both widths equally to keep the stair axis centered.
    clampOpening(wall, passage, edge);
    if (passage.height < 80) return;
    width = Math.min(width, passage.width - 2 * Math.abs(passage.offset - offset));
    openings.push({ ...passage, offset });
  }
  if (width < 32 - 1e-6) return;
  for (const o of openings) o.width = Math.floor(width + 1e-6);
  return openings;
}

function rebuildStairs(plan: PlanData, probe: PlanStore, floors: ChiefFloor[], point: ToPlan, stairs: Stair[], warnings: string[]): number {
  let rebuilt = 0, unresolved = false, obstructed = false;
  for (let i = 0; i + 1 < floors.length; i++) {
    const floor = floors[i];
    if (floor.stairs.some(s => s.kind === 'flight')) continue;
    const marks = [...floor.notes, ...floor.labels].map(n => ({
      at: point(n), text: n.text.toUpperCase().replace(/[\s/\\↑↓<>^]+/g, ''),
    })).filter(m => ['UP', 'DN', 'DOWN'].includes(m.text));
    if (!marks.some(m => m.text === 'UP') || !marks.some(m => m.text !== 'UP')) continue;
    const before = rebuilt;
    for (const room of probe.rooms(plan.levels[i].id)) {
      const inRoom = marks.filter(m => pointInPolygon(m.at, room.inner));
      const up = inRoom.find(m => m.text === 'UP'), down = inRoom.find(m => m.text !== 'UP');
      if (!up || !down || inRoom.length !== 2) continue;
      const s = stairFromMarks(plan, room, up.at, down.at, i, `chief-stair-${stairs.length + 1}`);
      if (!s) continue;
      const forward = { x: Math.sin(s.rotation), y: -Math.cos(s.rotation) };
      const top = add(s, scale(forward, s.tread * (s.risers! - 1)));
      const upper = plan.levels[i + 1];
      const arrival = probe.rooms(upper.id).find(r => insideOrOn(top, r.center));
      if (!arrival) continue;
      const passages = landingPassages(plan, probe, arrival, s, top, forward);
      if (passages) plan.openings.push(...passages);
      // Keep the warning for obstructions we could not resolve confidently.
      for (const w of probe.wallsOn(upper.id)) {
        if (w.kind === 'divider') continue;
        if (Math.abs(dot(norm(sub(w.b, w.a)), forward)) > 0.1) continue;
        const hit = closestOnSegment(top, w.a, w.b);
        if (hit.d > w.thickness / 2 + 6) continue;
        const offset = dist(w.a, hit.point);
        if (!plan.openings.some(o => o.wallId === w.id && o.kind !== 'window' && o.sill === 0 && Math.abs(o.offset - offset) < o.width / 2)) obstructed = true;
      }
      stairs.push(s);
      rebuilt++;
    }
    if ((rebuilt - before) * 2 < marks.length) unresolved = true;
  }
  if (rebuilt) warnings.push('Stairs estimated from UP and DN marks, enclosing walls and floor heights. Check the direction, steps and landings.');
  if (obstructed) warnings.push('A wall crosses the upper stair exit. The wall was kept as drawn. Review the landing and opening.');
  if (unresolved) warnings.push('Some stair marks could not be matched to a clear flight and upper floor. The notes were kept.');
  return rebuilt;
}

export function importStructures(plan: PlanData, probe: PlanStore, parsed: ParsedChiefPlan, floors: ChiefFloor[], point: ToPlan, warnings: string[]): StructureCounts {
  const stairs: Stair[] = [];
  let landings = 0;
  floors.forEach((floor, i) => {
    const level = plan.levels[i];
    for (const record of floor.stairs) {
      const id = `chief-stair-${stairs.length + 1}`;
      if (record.kind === 'landing') {
        const { x, y } = point(record.center);
        const s = makeStair(plan, 'landing', id, level.id, x, y, Math.atan2(record.dir.x, record.dir.y));
        stairs.push({ ...s, width: record.width, length: record.length, rise: record.height });
        landings++;
      } else {
        const { start, dir, length } = record.axis;
        const { x, y } = point(start);
        const s = makeStair(plan, 'straight', id, level.id, x, y, Math.atan2(dir.x, dir.y));
        stairs.push({ ...s, width: record.width, tread: length / record.treads, risers: record.treads + 1,
          bottom: record.bottom + level.elevation - (floor.elevation ?? level.elevation), rise: record.rise });
      }
    }
  });
  const stairFlights = stairs.length - landings;
  const existingOpenings = plan.openings.length;
  const rebuiltStairs = rebuildStairs(plan, probe, floors, point, stairs, warnings);
  const stairOpenings = plan.openings.length - existingOpenings;
  plan.stairs = stairs;

  if (parsed.roofPitch !== undefined) plan.settings.roofPitch = parsed.roofPitch;
  plan.roofPlanes = roofPlanes(plan, floors, point);
  const imported = plan.roofPlanes.length;
  // Preserve partial manual roofs as drawn. Never lay an automatic roof on
  // top of them or treat a collection of default objects as a building.
  if (!imported && parsed.roofPitch !== undefined && plan.walls.length && plan.levels.some(l => probe.footprints(l.id).length)) {
    const fallback = new Set<string>();
    try {
      plan.roofPlanes = generateRoofPlanes(plan, undefined, level => fallback.add(level.name)).filter(p => p.outline.length >= 3 &&
        p.outline.every(pt => Number.isFinite(pt.x) && Number.isFinite(pt.y)) &&
        Number.isFinite(p.baseHeight) && Math.abs(polygonArea(p.outline)) > 0.01);
    } catch {
      // Irregular or disconnected footprints must not prevent the drawing from opening.
    }
    if (plan.roofPlanes.length) {
      const check = fallback.size ? ` Some wall settings could not be followed on ${[...fallback].join(', ')}.` : '';
      warnings.push(`Roof estimated from the wall outlines and the plan's default pitch (${parsed.roofPitch} in 12).${check} Check gables, overhangs and intersections.`);
    } else warnings.push('The wall outlines could not produce a roof. Use Build > Roof to draw it.');
  }
  return { roofPlanes: imported, stairFlights, landings, rebuiltRoofPlanes: plan.roofPlanes.length - imported, rebuiltStairs, stairOpenings };
}
