// The framing plan: studs as cross boxes, headers as dashed (overhead)
// members with "2-2x10 HDR" labels, the joists of the platform above each
// floor (floor joists of the level above, or ceiling joists), rim joists,
// blocking, rafters, ridges, hips and valleys on the roof's level, and
// labelled direction arrows. Floor framing of a level is drawn on the plan of
// the level below it, as on a construction "second floor framing plan".
// Labels keep clear of each other and of text already on the plan (roof
// pitch labels, room sizes): each direction note tries a few positions
// inside its bay or roof plane and takes the first free one.
//
// Framing objects (Bearing Lines, Joist Direction lines, Framing Reference
// Markers, Blocking runs and drawn trusses) are drawn by their own drawer on
// the 'framing-lines' layer.

import type { App } from '../../core/app';
import type { DrawingBuilder, Prim, Stroke, TextPrim } from '../../core/drawing';
import { add, cross, dot, lineIntersect, norm, perp, pointInPolygon, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, TeeStem, Wall } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { wallPieces } from '../walls/pieces';
import { autoRef, isAutoMember } from './auto';
import { lumber } from './lumber';
import { convexHull, memberCorners, memberFootprint, type DirectionNote, type Member } from './members';
import { framingModel } from './model';
import { LINE_NAMES, lineRef, linesOf, type FramingLine } from './objects';
import { framingSettings, platformSettings } from './settings';
import { floorJoistSize } from './floors';
import { subtractIntervals } from './poly';
import { isFramedWall } from './walls';

// A near-grey "paper" so a dark plan background (planInk) turns it dark and the studs still read.
const WALL_BG = '#f4f2f0';

export const FRAMING_COLOR = '#9a6534';
export const FRAMING_DARK = '#6e4320';
const LABEL_COLOR = '#5c3a1c';
const LABEL_BG = 'rgba(255,255,255,0.85)';
const LINE_COLOR = '#2f6f9f';

const thin: Stroke = { color: FRAMING_COLOR, width: 0.5 };
const medium: Stroke = { color: FRAMING_COLOR, width: 0.85 };
const heavy: Stroke = { color: FRAMING_DARK, width: 1.25 };
const roof: Stroke = { color: '#8a5530', width: 0.6 };
const hidden: Stroke = { color: FRAMING_COLOR, width: 0.6, dash: [5, 3] };
const hiddenHeavy: Stroke = { color: FRAMING_DARK, width: 0.9, dash: [6, 3] };

const STUDS = new Set<Member['role']>(['stud', 'end-stud', 'corner-stud', 'king', 'jack']);

/** Text angle along a direction, kept upright. */
function upright(d: Vec2): number {
  let a = Math.atan2(d.y, d.x);
  if (a > Math.PI / 2 + 1e-6) a -= Math.PI;
  if (a < -Math.PI / 2 - 1e-6) a += Math.PI;
  return a;
}

/** Plan rectangle of a vertical member (its cross-section). */
function crossBox(d: DrawingBuilder, m: Member): void {
  const c = memberCorners(m).slice(0, 4).map((p) => ({ x: p.x, y: p.z }));
  // Corner order (bits +width, +depth): 0 (-,-), 1 (-,+), 2 (+,-), 3 (+,+).
  const ring = [c[0], c[1], c[3], c[2]];
  d.poly([...ring, ring[0], ring[2]], { stroke: thin });
  d.line(ring[1], ring[3], thin);
}

function arrowHead(d: DrawingBuilder, tip: Vec2, dir: Vec2, size: number, color: string): void {
  const back = sub(tip, scale(dir, size));
  const side = scale(perp(dir), size * 0.32);
  d.polygon([tip, add(back, side), sub(back, side)], { fill: color });
}

// ---------------------------------------------------------------------------
// Label boxes and collision avoidance

/** Corners of a text prim's box in plan inches (approximate glyph widths), grown by `pad` all round. */
export function textCorners(t: Pick<TextPrim, 'at' | 'text' | 'size' | 'px' | 'angle' | 'align' | 'baseline'>, zoom: number, pad = 0): Vec2[] {
  const size = t.px !== undefined ? t.px / Math.max(zoom, 1e-6) : t.size;
  const lines = t.text.split('\n');
  const tw = Math.max(...lines.map((l) => l.length)) * size * 0.6 + size * 0.4;
  const th = size * 1.2 * lines.length;
  const align = t.align ?? 'center';
  const w = tw + 2 * pad;
  const h = th + 2 * pad;
  const x0 = (align === 'left' ? 0 : align === 'right' ? -tw : -tw / 2) - pad;
  const y0 = (t.baseline === 'top' ? 0 : t.baseline === 'bottom' ? -th : -th / 2) - pad;
  const a = t.angle ?? 0;
  const c = Math.cos(a);
  const s = Math.sin(a);
  return [
    { x: x0, y: y0 },
    { x: x0 + w, y: y0 },
    { x: x0 + w, y: y0 + h },
    { x: x0, y: y0 + h },
  ].map((p) => ({ x: t.at.x + p.x * c - p.y * s, y: t.at.y + p.x * s + p.y * c }));
}

/** Do two convex polygons overlap (separating axis test)? */
export function boxesOverlap(A: Vec2[], B: Vec2[]): boolean {
  for (const poly of [A, B]) {
    for (let i = 0; i < poly.length; i++) {
      const p = poly[i];
      const q = poly[(i + 1) % poly.length];
      const n = { x: -(q.y - p.y), y: q.x - p.x };
      let aMin = Infinity;
      let aMax = -Infinity;
      let bMin = Infinity;
      let bMax = -Infinity;
      for (const v of A) {
        const k = v.x * n.x + v.y * n.y;
        aMin = Math.min(aMin, k);
        aMax = Math.max(aMax, k);
      }
      for (const v of B) {
        const k = v.x * n.x + v.y * n.y;
        bMin = Math.min(bMin, k);
        bMax = Math.max(bMax, k);
      }
      if (aMax <= bMin || bMax <= aMin) return false;
    }
  }
  return true;
}

/** A thin box around a segment, for arrows. */
function segmentBox(a: Vec2, b: Vec2, half: number): Vec2[] {
  const u = norm(sub(b, a));
  const n = scale(perp(u), half);
  return [add(a, n), add(b, n), sub(b, n), sub(a, n)];
}

const NOTE_SIZE = 5.5;

interface NoteLayout {
  at: Vec2;
  boxes: Vec2[][];
}

/** The note's arrow and label boxes at a centre point. */
function noteBoxes(n: DirectionNote, at: Vec2, zoom: number): Vec2[][] {
  const dir = norm(n.dir);
  const half = n.length / 2;
  const ang = upright(dir);
  const offset = scale(perp({ x: Math.cos(ang), y: Math.sin(ang) }), -6);
  return [
    segmentBox(sub(at, scale(dir, half)), add(at, scale(dir, half)), 4),
    textCorners({ at: add(at, offset), text: n.label, size: NOTE_SIZE, angle: ang, align: 'center', baseline: 'bottom' }, zoom, 1.5),
  ];
}

/**
 * Place a note where it overlaps nothing already placed, staying inside its region when it has one.
 * `labelObstacles` (walls) only keep the label off them: the arrow may cross a wall.
 */
export function placeNote(n: DirectionNote & { region?: Vec2[] }, obstacles: Vec2[][], zoom: number, labelObstacles: Vec2[][] = []): NoteLayout {
  const dir = norm(n.dir);
  const side = perp(dir);
  const steps = [0, 1, -1, 2, -2, 3, -3, 4, -4];
  const along = [0, 0.3, -0.3, 0.6, -0.6];
  const free = (boxes: Vec2[][]): boolean =>
    boxes.every((b) => obstacles.every((o) => !boxesOverlap(b, o))) && labelObstacles.every((o) => !boxesOverlap(boxes[1], o));
  const inside = (boxes: Vec2[][]): boolean => !n.region || boxes.every((b) => b.every((p) => pointInPolygon(p, n.region!)));
  let fallback: NoteLayout | null = null;
  for (const a of along) {
    for (const k of steps) {
      const at = add(add(n.at, scale(side, k * 16)), scale(dir, a * n.length));
      const boxes = noteBoxes(n, at, zoom);
      if (!inside(boxes)) continue;
      if (free(boxes)) return { at, boxes };
      fallback ??= { at, boxes };
    }
  }
  return fallback ?? { at: n.at, boxes: noteBoxes(n, n.at, zoom) };
}

function drawNote(d: DrawingBuilder, n: DirectionNote, at: Vec2, zoom: number): void {
  const dir = norm(n.dir);
  const half = n.length / 2;
  const a = sub(at, scale(dir, half));
  const b = add(at, scale(dir, half));
  const head = Math.min(9, Math.max(4, 9 / Math.max(zoom, 0.3)));
  const stroke: Stroke = n.kind === 'ceiling' ? { color: LABEL_COLOR, width: 1, dash: [6, 3] } : { color: LABEL_COLOR, width: 1 };
  d.line(add(a, scale(dir, head * 0.6)), sub(b, scale(dir, head * 0.6)), stroke);
  arrowHead(d, b, dir, head, LABEL_COLOR);
  // Joists span both ways (double-headed); rafters point up the slope.
  if (n.kind !== 'roof') arrowHead(d, a, scale(dir, -1), head, LABEL_COLOR);
  const ang = upright(dir);
  const offset = scale(perp({ x: Math.cos(ang), y: Math.sin(ang) }), -6);
  d.text(add(at, offset), n.label, { size: NOTE_SIZE, color: LABEL_COLOR, angle: ang, align: 'center', baseline: 'bottom', bg: LABEL_BG });
}

/** Text boxes of every visible text prim already drawn on this plan (pitch labels, room sizes...). */
function textObstacles(app: App, prims: Prim[], zoom: number, print: boolean): Vec2[][] {
  const out: Vec2[][] = [];
  for (const p of prims) {
    if (p.k !== 'text' || !p.text.trim()) continue;
    if (!print && p.layer && !app.isLayerVisible(p.layer)) continue;
    out.push(textCorners(p, zoom, 1));
  }
  return out;
}

/** Door swings (arcs) already on the plan, as convex sectors. */
function swingObstacles(app: App, prims: Prim[], print: boolean): Vec2[][] {
  const out: Vec2[][] = [];
  for (const p of prims) {
    if (p.k !== 'arc' || p.r < 12) continue;
    if (!print && p.layer && !app.isLayerVisible(p.layer)) continue;
    let sweep = p.ccw ? p.a1 - p.a0 : p.a0 - p.a1;
    sweep = ((sweep % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2);
    if (sweep < 1e-3 || sweep > Math.PI * 0.75) continue;
    const pts: Vec2[] = [p.c];
    for (let i = 0; i <= 6; i++) {
      const a = p.a0 + (p.ccw ? 1 : -1) * (sweep * i) / 6;
      pts.push({ x: p.c.x + Math.cos(a) * p.r, y: p.c.y + Math.sin(a) * p.r });
    }
    out.push(convexHull(pts));
  }
  return out;
}

// ---------------------------------------------------------------------------
// The framing plan

/**
 * Spans of a wall's faces (along it from end a) where walls tee into them:
 * between the points where the stem's faces meet the face, where the
 * outlines of a wall split at the T end.
 */
function teeGaps(w: Wall, stems: TeeStem[], byId: Map<string, Wall>): Record<'left' | 'right', { t0: number; t1: number }[]> {
  const out: Record<'left' | 'right', { t0: number; t1: number }[]> = { left: [], right: [] };
  const u = norm(sub(w.b, w.a));
  for (const t of stems) {
    const stem = byId.get(t.stemId);
    if (!stem) continue;
    const v = norm(sub(stem[t.stemEnd === 'a' ? 'b' : 'a'], t.p));
    const face = add(w.a, scale(perp(u), ((t.side === 'left' ? 1 : -1) * w.thickness) / 2));
    const hits: number[] = [];
    for (const k of [-1, 1]) {
      const x = lineIntersect(face, u, add(t.p, scale(perp(v), (k * stem.thickness) / 2)), v);
      if (x) hits.push(dot(sub(x, w.a), u));
    }
    if (hits.length === 2) out[t.side].push({ t0: Math.min(...hits), t1: Math.max(...hits) });
  }
  return out;
}

/** The parts of a face edge ab of wall w outside the gaps (spans along w). */
function openSpans(w: Wall, a: Vec2, b: Vec2, gaps: { t0: number; t1: number }[]): [Vec2, Vec2][] {
  if (!gaps.length) return [[a, b]];
  const u = norm(sub(w.b, w.a));
  const sa = dot(sub(a, w.a), u);
  const sb = dot(sub(b, w.a), u);
  const at = (s: number): Vec2 => add(a, scale(sub(b, a), (s - sa) / (sb - sa)));
  const spans = subtractIntervals([{ t0: Math.min(sa, sb), t1: Math.max(sa, sb), e0: -1, e1: -1 }], gaps);
  return spans.filter((iv) => iv.t1 - iv.t0 > 0.05).map((iv) => [at(iv.t0), at(iv.t1)]);
}

/** Emit the framing plan for one level (layers 'framing' and 'framing-labels'). */
export function drawFramingPlan(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  if (!opts.print && !app.isLayerVisible('framing') && !app.isLayerVisible('framing-labels')) return;
  const model = framingModel(app);
  const members = model.members.filter((m) => m.planLevelId === level.id);
  if (!members.length && !model.notes.some((n) => n.planLevelId === level.id)) return;
  // Stored members, and the members of drawn trusses and blocking runs, select on their own.
  // Automatic members do too, but the studs and headers inside a wall leave the wall on top.
  const drawMember = (m: Member, fn: () => void): void => {
    if (m.storedId || m.owner?.startsWith('line:')) d.with({ ref: m.ref ?? null, pick: 1 }, fn);
    else if (isAutoMember(m)) d.with({ ref: autoRef(m), pick: m.group === 'wall' ? 0.5 : 1 }, fn);
    else fn();
  };

  d.with({ layer: 'framing', ref: null }, () => {
    // Subfloor outlines of the platform above.
    for (const p of model.platforms) if (p.planLevelId === level.id) d.polygon(p.outline, { stroke: { color: '#b08a5c', width: 0.75, dash: [10, 4, 2, 4] } });
    // Platforms and roofs first, walls on top.
    for (const m of members) {
      drawMember(m, () => {
        switch (m.role) {
          case 'floor-joist':
          case 'ceiling-joist':
            d.polygon(memberFootprint(m), { stroke: m.role === 'ceiling-joist' ? hidden : thin, fill: m.storedId ? 'rgba(154,101,52,0.06)' : undefined });
            break;
          case 'rim-joist':
          case 'trimmer-joist':
          case 'hole-header':
            d.polygon(memberFootprint(m), { stroke: medium, fill: 'rgba(154,101,52,0.12)' });
            break;
          case 'blocking':
            if (m.group !== 'wall') d.polygon(memberFootprint(m), { stroke: thin, fill: 'rgba(154,101,52,0.18)' });
            break;
          case 'rafter':
          case 'lookout':
            d.polygon(memberFootprint(m), { stroke: roof, fill: m.storedId ? 'rgba(138,85,48,0.06)' : undefined });
            break;
          case 'truss-chord':
            if (m.chord === 'top' || (m.group !== 'roof' && m.chord === 'bottom')) d.polygon(memberFootprint(m), { stroke: roof });
            break;
          case 'ridge':
          case 'hip':
          case 'valley':
          case 'roof-beam':
            d.polygon(memberFootprint(m), { stroke: heavy, fill: 'rgba(110,67,32,0.18)' });
            break;
          case 'subfascia':
            d.polygon(memberFootprint(m), { stroke: medium });
            break;
          case 'collar-tie':
            d.polygon(memberFootprint(m), { stroke: hidden });
            break;
          case 'general-framing':
            d.polygon(memberFootprint(m), { stroke: medium, fill: 'rgba(154,101,52,0.12)' });
            break;
          default:
            if (m.storedId && !STUDS.has(m.role) && m.group !== 'wall') d.polygon(memberFootprint(m), { stroke: thin });
            break;
        }
      });
    }
    // Framed walls become light outlines so their studs read (CAD framing-plan style).
    const outlines = app.store.outlines(level.id);
    const openings = app.store.openingsOn(level.id);
    const walls = app.store.wallsOn(level.id);
    const tees = app.store.teeStems(level.id);
    // Wall ends on another wall's middle (a T) are joined to it.
    const stemEnds = new Set([...tees.values()].flatMap((list) => list.map((t) => `${t.stemId}:${t.stemEnd}`)));
    const joined = (p: Vec2, self: string, end: 'a' | 'b'): boolean =>
      stemEnds.has(`${self}:${end}`) || walls.some((o) => o.id !== self && (samePoint(o.a, p) || samePoint(o.b, p)));
    const byId = new Map(walls.map((w) => [w.id, w]));
    const edgeStroke: Stroke = { color: '#3b3a36', width: 0.75 };
    for (const w of walls) {
      const outline = outlines.get(w.id);
      if (!outline || !isFramedWall(app.store.data, w)) continue;
      const u = norm(sub(w.b, w.a));
      const { pieces } = wallPieces(
        w,
        outline,
        openings.filter((o) => o.wallId === w.id),
      );
      const endA = joined(w.a, w.id, 'a');
      const endB = joined(w.b, w.id, 'b');
      // Where walls tee into a face it stays open, as where the pieces of a wall split there meet them.
      const gaps = teeGaps(w, tees.get(w.id) ?? [], byId);
      for (const p of pieces) {
        d.polygon(p.poly, { fill: WALL_BG });
        // Outline the faces and the jambs/free ends, but not the seams where walls join.
        for (let i = 0; i < p.poly.length; i++) {
          const a = p.poly[i];
          const b = p.poly[(i + 1) % p.poly.length];
          const len = Math.hypot(b.x - a.x, b.y - a.y);
          if (len < 0.05) continue;
          const along = Math.abs(((b.x - a.x) * u.x + (b.y - a.y) * u.y) / len);
          if (along > 0.999) {
            const side = cross(u, sub(add(a, b), add(w.a, w.a))) > 0 ? 'left' : 'right';
            for (const [s, t] of openSpans(w, a, b, gaps[side])) d.line(s, t, edgeStroke);
            continue;
          }
          if (along > 0.02) continue;
          const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
          const s = (mid.x - w.a.x) * u.x + (mid.y - w.a.y) * u.y;
          const atA = s < 0.5;
          const atB = s > Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y) - 0.5;
          if ((atA && endA) || (atB && endB)) continue;
          d.line(a, b, edgeStroke);
        }
        // Bearing walls are marked like Chief's framing plans: a bold line down the middle.
        if (w.bearing) d.line(w.a, w.b, { color: FRAMING_DARK, width: 1, dash: [12, 3, 2, 3] });
      }
    }
    for (const m of members) {
      if (STUDS.has(m.role)) drawMember(m, () => crossBox(d, m));
      // Stored sills and wall blocking show (and select) in plan; plates lie under the whole wall and are picked in 3D.
      else if (m.group === 'wall' && m.storedId && (m.role === 'rough-sill' || m.role === 'blocking')) drawMember(m, () => d.polygon(memberFootprint(m), { stroke: thin }));
    }
    // Headers (overhead: dashed).
    for (const m of members) if (m.role === 'header') drawMember(m, () => d.polygon(memberFootprint(m), { stroke: hiddenHeavy }));
  });

  d.with({ layer: 'framing-labels', ref: null }, () => {
    const placed: Vec2[][] = [];
    const texts = textObstacles(app, d.prims, opts.zoom, opts.print);
    const swings = swingObstacles(app, d.prims, opts.print);
    for (const m of members) {
      if (m.role !== 'header' || !m.label) continue;
      const o = m.ref?.type === 'opening' ? app.store.opening(m.ref.id) : undefined;
      const w = o ? app.store.wall(o.wallId) : undefined;
      let mid = { x: (m.a.x + m.b.x) / 2, y: (m.a.z + m.b.z) / 2 };
      const dir = norm({ x: m.b.x - m.a.x, y: m.b.z - m.a.z });
      const ang = upright(dir);
      // Centred on the wall, just outside its face: on the side the text reads from, unless a
      // door swing or other text is there.
      if (w) mid = add(w.a, scale(dir, (mid.x - w.a.x) * dir.x + (mid.y - w.a.y) * dir.y));
      const side = perp({ x: Math.cos(ang), y: Math.sin(ang) });
      const off = (w ? w.thickness / 2 : 3) + 1.5;
      const label = m.label;
      const at0 = add(mid, scale(side, -off));
      const box = (at: Vec2, baseline: 'bottom' | 'top'): Vec2[] => textCorners({ at, text: label, size: 4.5, angle: ang, align: 'center', baseline }, opts.zoom);
      const clear = (b: Vec2[]): boolean => [...swings, ...texts, ...placed].every((x) => !boxesOverlap(b, x));
      let at = at0;
      let baseline: 'bottom' | 'top' = 'bottom';
      if (!clear(box(at0, 'bottom'))) {
        const at1 = add(mid, scale(side, off));
        if (clear(box(at1, 'top'))) {
          at = at1;
          baseline = 'top';
        }
      }
      d.text(at, label, { size: 4.5, color: LABEL_COLOR, angle: ang, align: 'center', baseline });
      placed.push(box(at, baseline));
    }
    // Direction notes: rafters first (their planes are crowded with pitch labels), then joists.
    // Their labels also keep off the walls (the arrows may cross them).
    const obstacles = [...texts, ...swings, ...placed];
    const wallBoxes: Vec2[][] = [];
    for (const o of app.store.outlines(level.id).values()) wallBoxes.push(convexHull([o.aLeft, o.aRight, o.bRight, o.bLeft]));
    const notes = model.notes.filter((n) => n.planLevelId === level.id).sort((a, b) => (a.kind === 'roof' ? 0 : 1) - (b.kind === 'roof' ? 0 : 1));
    for (const n of notes) {
      const lay = placeNote(n, obstacles, opts.zoom, wallBoxes);
      drawNote(d, n, lay.at, opts.zoom);
      obstacles.push(...lay.boxes);
    }
  });
}

// ---------------------------------------------------------------------------
// Framing objects

/** Label for a Joist Direction line: the joists of its platform. */
export function joistDirectionLabel(app: App, l: FramingLine): string {
  const s = framingSettings(app.store.data.settings);
  const mid = scale(add(l.a, l.b), 0.5);
  const above = app.store.levelAbove(l.levelId);
  const overFloor = above && app.store.rooms(above.id).some((r) => pointInPolygon(mid, r.center));
  const level = app.store.level(l.levelId);
  const size = l.size ?? (overFloor && above ? floorJoistSize(s, above) : platformSettings(s, level, 'ceiling').size);
  const spacing = l.spacing ?? (overFloor && above ? platformSettings(s, above, 'floor').spacing : platformSettings(s, level, 'ceiling').spacing);
  return `${lumber(size).label} @ ${spacing}" O.C.`;
}

const lineStroke = (l: FramingLine): Stroke => {
  switch (l.kind) {
    case 'bearing-line':
      return { color: LINE_COLOR, width: 1.6, dash: [14, 4, 3, 4] };
    case 'joist-direction':
      return { color: LINE_COLOR, width: 1 };
    case 'blocking':
      return { color: FRAMING_DARK, width: 0.6, dash: [3, 3] };
    default:
      return { color: FRAMING_DARK, width: 0.9, dash: [10, 3] };
  }
};

/** Draw one framing line (also used for tool previews). */
export function drawFramingLine(d: DrawingBuilder, l: FramingLine, label: string | null, zoom: number, color?: string): void {
  const st = lineStroke(l);
  if (color) st.color = color;
  if (l.kind === 'reference-marker') {
    const r = 5;
    d.circle(l.a, r, { stroke: { color: color ?? LINE_COLOR, width: 1 }, fill: 'rgba(47,111,159,0.10)' });
    d.line(add(l.a, { x: -r * 1.6, y: 0 }), add(l.a, { x: r * 1.6, y: 0 }), { color: color ?? LINE_COLOR, width: 0.8 });
    d.line(add(l.a, { x: 0, y: -r * 1.6 }), add(l.a, { x: 0, y: r * 1.6 }), { color: color ?? LINE_COLOR, width: 0.8 });
    d.text(add(l.a, { x: r * 1.4, y: -r * 1.4 }), 'FR', { size: 5, color: color ?? LINE_COLOR, align: 'left', baseline: 'bottom', bold: true });
    return;
  }
  const L = Math.hypot(l.b.x - l.a.x, l.b.y - l.a.y);
  if (L < 0.5) return;
  const dir = scale(sub(l.b, l.a), 1 / L);
  if (l.kind === 'joist-direction') {
    const head = Math.min(9, Math.max(4, 9 / Math.max(zoom, 0.3)));
    d.line(add(l.a, scale(dir, head * 0.6)), sub(l.b, scale(dir, head * 0.6)), st);
    arrowHead(d, l.b, dir, head, st.color);
    arrowHead(d, l.a, scale(dir, -1), head, st.color);
  } else d.line(l.a, l.b, st);
  if (label) {
    const ang = upright(dir);
    const offset = scale(perp({ x: Math.cos(ang), y: Math.sin(ang) }), -4);
    d.text(add(scale(add(l.a, l.b), 0.5), offset), label, { size: 5, color: st.color, angle: ang, align: 'center', baseline: 'bottom', bg: LABEL_BG });
  }
}

/** Plan label of a framing line. */
export function framingLineLabel(app: App, l: FramingLine): string | null {
  switch (l.kind) {
    case 'joist-direction':
      return joistDirectionLabel(app, l);
    case 'bearing-line':
      return 'BEARING LINE';
    case 'roof-truss':
      return 'ROOF TRUSS';
    case 'girder-truss':
      return `GIRDER TRUSS (${l.plies ?? 2}-PLY)`;
    case 'floor-truss':
      return 'FLOOR TRUSS';
    case 'blocking':
      return null;
    default:
      return LINE_NAMES[l.kind];
  }
}

/** Framing lines that steer automatic framing (shown in every view); trusses and blocking runs are framing (Framing layer). */
const DIRECTIVE = new Set<FramingLine['kind']>(['bearing-line', 'joist-direction', 'reference-marker']);

/** The 'framing-lines' drawer: framing objects drawn with the Build > Framing tools. */
export function drawFramingLines(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  for (const l of linesOf(app.store.data)) {
    if (l.levelId !== level.id) continue;
    d.with({ layer: DIRECTIVE.has(l.kind) ? 'framing-lines' : 'framing', ref: lineRef(l.id), pick: 3 }, () => {
      // An invisible wide hit line so thin lines are easy to click.
      if (!opts.print && l.kind !== 'reference-marker') d.line(l.a, l.b, { color: 'rgba(0,0,0,0)', width: 6 });
      drawFramingLine(d, l, framingLineLabel(app, l), opts.zoom);
    });
  }
}
