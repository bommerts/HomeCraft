// Small plan thumbnails (SVG markup) for template cards: room fills, walls
// with their door/window gaps and window panes, one drawing per floor side
// by side. Pure string output (no DOM), so it can be tested.

import type { Vec2 } from '../../core/geometry';
import { PlanStore, type PlanData } from '../../core/model';
import { wallKindOf } from '../../core/registry';
import { wallPieces } from '../walls/pieces';

export interface PlanStats {
  floors: number;
  /** Interior room area (square inches) over all floors. */
  area: number;
  walls: number;
}

const f = (n: number): string => (Math.round(n * 10) / 10).toString();
const path = (pts: Vec2[]): string => `M${pts.map((p) => `${f(p.x)} ${f(p.y)}`).join('L')}Z`;

function loadStore(plan: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(plan);
  return s;
}

export function planStats(plan: PlanData): PlanStats {
  const s = loadStore(plan);
  const floors = s.data.levels.filter((l) => s.wallsOn(l.id).length > 0).length;
  const area = s.allRooms().reduce((t, r) => t + Math.abs(r.area), 0);
  return { floors: Math.max(floors, 1), area, walls: s.data.walls.length };
}

/** An empty-plan thumbnail: a sheet with a faint grid. */
function blankSvg(label: string, w: number, h: number): string {
  const lines: string[] = [];
  for (let x = 10; x < w; x += 10) lines.push(`M${x} 0V${h}`);
  for (let y = 10; y < h; y += 10) lines.push(`M0 ${y}H${w}`);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="${label}">` +
    `<path d="${lines.join('')}" stroke="#e7e3da" stroke-width="0.6" fill="none"/>` +
    `<path d="M${w / 2 - 18} ${h / 2 + 14}V${h / 2 - 4}L${w / 2} ${h / 2 - 18}L${w / 2 + 18} ${h / 2 - 4}V${h / 2 + 14}Z" fill="none" stroke="#b9b4a8" stroke-width="1.6" stroke-linejoin="round" stroke-dasharray="4 3"/>` +
    `<text x="${w / 2}" y="${h - 9}" text-anchor="middle" font-size="9" fill="#9a958a" font-family="Segoe UI, system-ui, sans-serif">${label}</text>` +
    `</svg>`
  );
}

/**
 * SVG markup of the plan's floors, fitted into w × h pixels. `emptyLabel` is
 * shown for plans with no walls.
 */
export function planThumbnail(plan: PlanData, w = 168, h = 104, emptyLabel = 'Empty plan'): string {
  let s: PlanStore;
  try {
    s = loadStore(plan);
  } catch {
    return blankSvg('Unreadable', w, h);
  }
  const levels = s.data.levels.filter((l) => s.wallsOn(l.id).length > 0).slice(0, 3);
  if (!levels.length) return blankSvg(emptyLabel, w, h);

  // Bounds of each floor's walls.
  const boxes = levels.map((l) => {
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    for (const o of s.outlines(l.id).values()) {
      for (const p of [o.aLeft, o.aRight, o.bLeft, o.bRight]) {
        x0 = Math.min(x0, p.x);
        y0 = Math.min(y0, p.y);
        x1 = Math.max(x1, p.x);
        y1 = Math.max(y1, p.y);
      }
    }
    return { x0, y0, x1, y1 };
  });
  const gap = Math.max(...boxes.map((b) => b.x1 - b.x0)) * 0.12;
  const totalW = boxes.reduce((t, b) => t + (b.x1 - b.x0), 0) + gap * (boxes.length - 1);
  const totalH = Math.max(...boxes.map((b) => b.y1 - b.y0));
  const pad = 0.08;
  const scale = Math.min((w * (1 - 2 * pad)) / totalW, (h * (1 - 2 * pad)) / totalH);
  let cursor = (w - totalW * scale) / 2;

  const rooms: string[] = [];
  const walls: string[] = [];
  const glass: string[] = [];
  boxes.forEach((b, i) => {
    const level = levels[i];
    const ox = cursor;
    const oy = (h - (b.y1 - b.y0) * scale) / 2;
    const tr = (p: Vec2): Vec2 => ({ x: ox + (p.x - b.x0) * scale, y: oy + (p.y - b.y0) * scale });
    cursor += (b.x1 - b.x0 + gap) * scale;
    for (const r of s.rooms(level.id)) rooms.push(path(r.inner.map(tr)));
    const outlines = s.outlines(level.id);
    const openings = s.openingsOn(level.id);
    for (const wall of s.wallsOn(level.id)) {
      const o = outlines.get(wall.id);
      if (!o) continue;
      const kind = wallKindOf(wall);
      if (kind.build3d && kind.hostsOpenings === false) continue; // dividers and other special walls
      const mine = openings.filter((x) => x.wallId === wall.id);
      const { pieces, gaps } = wallPieces(wall, o, mine);
      for (const p of pieces) walls.push(path(p.poly.map(tr)));
      for (const g of gaps) if (g.opening.kind === 'window') glass.push(path(g.rect.map(tr)));
    }
  });
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="Plan preview">` +
    `<path d="${rooms.join('')}" fill="#f1e9da"/>` +
    `<path d="${glass.join('')}" fill="#a9d4ef"/>` +
    `<path d="${walls.join('')}" fill="#34322d"/>` +
    `</svg>`
  );
}
