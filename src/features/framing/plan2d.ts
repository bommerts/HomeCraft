// The framing plan: studs as cross boxes, headers as dashed (overhead)
// members with "2-2x10 HDR" labels, the joists of the platform above each
// floor (floor joists of the level above, or ceiling joists), rim joists,
// blocking, rafters, ridges, hips and valleys on the roof's level, and
// labelled direction arrows. Floor framing of a level is drawn on the plan of
// the level below it, as on a construction "second floor framing plan".

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, norm, perp, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { wallPieces } from '../walls/pieces';
import { memberCorners, memberFootprint, type DirectionNote, type Member } from './members';
import { framingModel } from './model';
import { isFramedWall } from './walls';

const WALL_BG = '#f3ece0';

export const FRAMING_COLOR = '#9a6534';
export const FRAMING_DARK = '#6e4320';
const LABEL_COLOR = '#5c3a1c';
const LABEL_BG = 'rgba(255,255,255,0.85)';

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

function drawNote(d: DrawingBuilder, n: DirectionNote, zoom: number): void {
  const dir = norm(n.dir);
  const half = n.length / 2;
  const a = sub(n.at, scale(dir, half));
  const b = add(n.at, scale(dir, half));
  const head = Math.min(9, Math.max(4, 9 / Math.max(zoom, 0.3)));
  const stroke: Stroke = n.kind === 'ceiling' ? { color: LABEL_COLOR, width: 1, dash: [6, 3] } : { color: LABEL_COLOR, width: 1 };
  d.line(add(a, scale(dir, head * 0.6)), sub(b, scale(dir, head * 0.6)), stroke);
  arrowHead(d, b, dir, head, LABEL_COLOR);
  // Joists span both ways (double-headed); rafters point up the slope.
  if (n.kind !== 'roof') arrowHead(d, a, scale(dir, -1), head, LABEL_COLOR);
  const ang = upright(dir);
  const offset = scale(perp({ x: Math.cos(ang), y: Math.sin(ang) }), -6);
  d.text(add(n.at, offset), n.label, { size: 5.5, color: LABEL_COLOR, angle: ang, align: 'center', baseline: 'bottom', bg: LABEL_BG });
}

/** Emit the framing plan for one level (layers 'framing' and 'framing-labels'). */
export function drawFramingPlan(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  if (!opts.print && !app.isLayerVisible('framing') && !app.isLayerVisible('framing-labels')) return;
  const model = framingModel(app);
  const members = model.members.filter((m) => m.planLevelId === level.id);
  if (!members.length && !model.notes.some((n) => n.planLevelId === level.id)) return;

  d.with({ layer: 'framing', ref: null }, () => {
    // Subfloor outlines of the platform above.
    for (const p of model.platforms) if (p.planLevelId === level.id) d.polygon(p.outline, { stroke: { color: '#b08a5c', width: 0.75, dash: [10, 4, 2, 4] } });
    // Platforms and roofs first, walls on top.
    for (const m of members) {
      switch (m.role) {
        case 'floor-joist':
        case 'ceiling-joist':
          d.polygon(memberFootprint(m), { stroke: m.role === 'ceiling-joist' ? hidden : thin });
          break;
        case 'rim-joist':
        case 'trimmer-joist':
        case 'hole-header':
          d.polygon(memberFootprint(m), { stroke: medium, fill: 'rgba(154,101,52,0.12)' });
          break;
        case 'blocking': {
          const fp = memberFootprint(m);
          d.polygon(fp, { stroke: thin });
          break;
        }
        case 'rafter':
          d.polygon(memberFootprint(m), { stroke: roof });
          break;
        case 'truss-chord':
          if (m.chord === 'top') d.polygon(memberFootprint(m), { stroke: roof });
          break;
        case 'ridge':
        case 'hip':
        case 'valley':
          d.polygon(memberFootprint(m), { stroke: heavy, fill: 'rgba(110,67,32,0.18)' });
          break;
        case 'subfascia':
          d.polygon(memberFootprint(m), { stroke: medium });
          break;
        case 'collar-tie':
          d.polygon(memberFootprint(m), { stroke: hidden });
          break;
        default:
          break;
      }
    }
    // Framed walls become light outlines so their studs read (CAD framing-plan style).
    const outlines = app.store.outlines(level.id);
    const openings = app.store.openingsOn(level.id);
    const walls = app.store.wallsOn(level.id);
    const joined = (p: Vec2, self: string): boolean => walls.some((o) => o.id !== self && (samePoint(o.a, p) || samePoint(o.b, p)));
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
      const endA = joined(w.a, w.id);
      const endB = joined(w.b, w.id);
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
            d.line(a, b, edgeStroke);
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
      }
    }
    for (const m of members) {
      if (STUDS.has(m.role)) crossBox(d, m);
    }
    // Headers (overhead: dashed).
    for (const m of members) if (m.role === 'header') d.polygon(memberFootprint(m), { stroke: hiddenHeavy });
  });

  d.with({ layer: 'framing-labels', ref: null }, () => {
    for (const m of members) {
      if (m.role !== 'header' || !m.label) continue;
      const o = m.ref ? app.store.opening(m.ref.id) : undefined;
      const w = o ? app.store.wall(o.wallId) : undefined;
      let mid = { x: (m.a.x + m.b.x) / 2, y: (m.a.z + m.b.z) / 2 };
      const dir = norm({ x: m.b.x - m.a.x, y: m.b.z - m.a.z });
      const ang = upright(dir);
      // Centred on the wall, just outside its face on the side the text reads from.
      if (w) mid = add(w.a, scale(dir, (mid.x - w.a.x) * dir.x + (mid.y - w.a.y) * dir.y));
      const side = perp({ x: Math.cos(ang), y: Math.sin(ang) });
      const off = (w ? w.thickness / 2 : 3) + 1.5;
      d.text(add(mid, scale(side, -off)), m.label, { size: 4.5, color: LABEL_COLOR, angle: ang, align: 'center', baseline: 'bottom' });
    }
    for (const n of model.notes) if (n.planLevelId === level.id) drawNote(d, n, opts.zoom);
  });
}
