// Small plan thumbnails (SVG markup) for template cards: Floor 1 drawn like
// a plan view (room fills, walls with their door/window gaps and window
// panes) on its site (terrain, property lines, driveways and paths, fences
// and plants), and the card's statistics (living floors and living area,
// counted like the Area Summary). Pure string output (no DOM), so it can
// be tested.

import type { Vec2 } from '../../core/geometry';
import { PlanStore, type Level, type PlanData, type Wall } from '../../core/model';
import { catalog, wallKindOf } from '../../core/registry';
import { floorSummaries, totalSummary } from '../room-types/area';
import { ribbonPolygon } from '../site/geom';
import type { Fence, Paved, PropertyLine, Terrain } from '../site/model';
import { wallPieces } from '../walls/pieces';

export interface PlanStats {
  /** Living floors (foundation levels and empty floors are not counted). */
  floors: number;
  /** Living area (standard area of rooms that count as living area), square inches. */
  living: number;
  /** Garage area, square inches. */
  garage: number;
  walls: number;
  /** The plan's settings once loaded (every feature's defaults applied, e.g. wall-type thicknesses). */
  settings: PlanData['settings'];
}

const f = (n: number): string => (Math.round(n * 10) / 10).toString();
const path = (pts: Vec2[], close = true): string => (pts.length ? `M${pts.map((p) => `${f(p.x)} ${f(p.y)}`).join('L')}${close ? 'Z' : ''}` : '');

function loadStore(plan: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(plan);
  return s;
}

/** Foundation walls (built by Build Foundation) are not part of a living floor. */
const isFoundationWall = (w: Wall & { foundationAuto?: boolean }): boolean => w.kind === 'foundation' || !!w.foundationAuto;

/** Levels people live on: floors with walls, and basements with walls other than foundation walls. */
export function livingLevels(s: PlanStore): Level[] {
  return s.data.levels.filter((l) => s.wallsOn(l.id).some((w) => !isFoundationWall(w)));
}

/** Floor 1 (or the lowest living level when Floor 1 has nothing drawn). */
function mainLevel(s: PlanStore): Level | undefined {
  const living = livingLevels(s);
  return living.find((l) => l.kind === 'floor') ?? living[0];
}

export function planStats(plan: PlanData): PlanStats {
  const s = loadStore(plan);
  const living = livingLevels(s);
  const ids = new Set(living.map((l) => l.id));
  const t = totalSummary(floorSummaries(s).filter((x) => ids.has(x.levelId)));
  return { floors: living.length, living: t.living, garage: t.garage, walls: s.data.walls.length, settings: s.data.settings };
}

function escXml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

/** An empty-plan thumbnail: a sheet with a faint grid. */
function blankSvg(label: string, w: number, h: number): string {
  const safe = escXml(label);
  const lines: string[] = [];
  for (let x = 10; x < w; x += 10) lines.push(`M${x} 0V${h}`);
  for (let y = 10; y < h; y += 10) lines.push(`M0 ${y}H${w}`);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="${safe}">` +
    `<path d="${lines.join('')}" stroke="#e7e3da" stroke-width="0.6" fill="none"/>` +
    `<path d="M${w / 2 - 18} ${h / 2 + 14}V${h / 2 - 4}L${w / 2} ${h / 2 - 18}L${w / 2 + 18} ${h / 2 - 4}V${h / 2 + 14}Z" fill="none" stroke="#b9b4a8" stroke-width="1.6" stroke-linejoin="round" stroke-dasharray="4 3"/>` +
    `<text x="${w / 2}" y="${h - 9}" text-anchor="middle" font-size="9" fill="#9a958a" font-family="Segoe UI, system-ui, sans-serif">${safe}</text>` +
    `</svg>`
  );
}

interface SiteData {
  terrain?: Terrain;
  propertyLines?: PropertyLine[];
  paved?: Paved[];
  fences?: Fence[];
}

const isPlant = (catalogId: string): boolean => /^plants\b/i.test(catalog.get(catalogId)?.category ?? '');

/**
 * SVG markup of Floor 1 and the site, fitted into w × h pixels. `emptyLabel`
 * is shown for plans with nothing drawn.
 */
export function planThumbnail(plan: PlanData, w = 168, h = 104, emptyLabel = 'Empty plan'): string {
  let s: PlanStore;
  try {
    s = loadStore(plan);
  } catch {
    return blankSvg('Unreadable', w, h);
  }
  const level = mainLevel(s);
  const site = s.data as PlanData & SiteData;
  const siteLevel = (s.data.levels.find((l) => l.kind === 'floor') ?? s.data.levels[0]).id;
  const terrain = site.terrain?.perimeter?.length && site.terrain.perimeter.length >= 3 ? site.terrain.perimeter : null;
  const property = (site.propertyLines ?? []).filter((p) => p.pts?.length >= 2);
  const paved = (site.paved ?? [])
    .filter((p) => p.pts?.length >= 2)
    .map((p) => (p.shape === 'area' ? p.pts : ribbonPolygon(p.pts, p.width)))
    .filter((p) => p.length >= 3);
  const fences = (site.fences ?? []).filter((x) => x.pts?.length >= 2);
  const plants = s.data.objects.filter((o) => o.levelId === siteLevel && isPlant(o.catalogId));
  if (!level && !terrain && !property.length && !paved.length && !plants.length) return blankSvg(emptyLabel, w, h);

  // Bounds of everything drawn.
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  const grow = (p: Vec2, r = 0): void => {
    x0 = Math.min(x0, p.x - r);
    y0 = Math.min(y0, p.y - r);
    x1 = Math.max(x1, p.x + r);
    y1 = Math.max(y1, p.y + r);
  };
  const outlines = level ? s.outlines(level.id) : new Map();
  for (const o of outlines.values()) for (const p of [o.aLeft, o.aRight, o.bLeft, o.bRight]) grow(p);
  for (const p of terrain ?? []) grow(p);
  for (const l of property) for (const p of l.pts) grow(p);
  for (const poly of paved) for (const p of poly) grow(p);
  for (const fe of fences) for (const p of fe.pts) grow(p);
  for (const o of plants) grow({ x: o.x, y: o.y }, Math.max(o.width, o.depth) / 2);
  if (!Number.isFinite(x0) || x1 - x0 < 1e-6 || y1 - y0 < 1e-6) return blankSvg(emptyLabel, w, h);

  const pad = 0.08;
  const scale = Math.min((w * (1 - 2 * pad)) / (x1 - x0), (h * (1 - 2 * pad)) / (y1 - y0));
  const ox = (w - (x1 - x0) * scale) / 2;
  const oy = (h - (y1 - y0) * scale) / 2;
  const tr = (p: Vec2): Vec2 => ({ x: ox + (p.x - x0) * scale, y: oy + (p.y - y0) * scale });

  const rooms: string[] = [];
  const walls: string[] = [];
  const glass: string[] = [];
  if (level) {
    for (const r of s.rooms(level.id)) rooms.push(path(r.inner.map(tr)));
    const openings = s.openingsOn(level.id);
    for (const wall of s.wallsOn(level.id)) {
      const o = outlines.get(wall.id);
      if (!o || isFoundationWall(wall)) continue;
      const kind = wallKindOf(wall);
      if (kind.build3d && kind.hostsOpenings === false) continue; // dividers and other special walls
      const mine = openings.filter((x) => x.wallId === wall.id);
      const { pieces, gaps } = wallPieces(wall, o, mine);
      for (const p of pieces) walls.push(path(p.poly.map(tr)));
      for (const g of gaps) if (g.opening.kind === 'window') glass.push(path(g.rect.map(tr)));
    }
  }
  const plantMarks = plants.map((o) => {
    const c = tr({ x: o.x, y: o.y });
    const r = Math.max(1.2, (Math.max(o.width, o.depth) / 2) * scale);
    return `<circle cx="${f(c.x)}" cy="${f(c.y)}" r="${f(r)}"/>`;
  });
  const stroke = Math.max(0.6, Math.min(1.2, scale * 6));
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="Plan preview">` +
    (terrain ? `<path d="${path(terrain.map(tr))}" fill="#e6efdc" stroke="#b9cfa5" stroke-width="0.6"/>` : '') +
    (paved.length ? `<path d="${paved.map((p) => path(p.map(tr))).join('')}" fill="#d9d6cf" stroke="#bdb8ae" stroke-width="0.5"/>` : '') +
    (property.length
      ? `<path d="${property.map((l) => path(l.pts.map(tr), l.closed)).join('')}" fill="none" stroke="#b0503c" stroke-width="${f(stroke)}" stroke-dasharray="5 2 1 2"/>`
      : '') +
    (fences.length ? `<path d="${fences.map((fe) => path(fe.pts.map(tr), !!fe.closed)).join('')}" fill="none" stroke="#8a7a62" stroke-width="${f(stroke)}"/>` : '') +
    (rooms.length ? `<path d="${rooms.join('')}" fill="#f1e9da"/>` : '') +
    (glass.length ? `<path d="${glass.join('')}" fill="#a9d4ef"/>` : '') +
    (walls.length ? `<path d="${walls.join('')}" fill="#34322d"/>` : '') +
    (plantMarks.length ? `<g fill="#7fae63" fill-opacity="0.75" stroke="#4f7d3a" stroke-width="0.6">${plantMarks.join('')}</g>` : '') +
    `</svg>`
  );
}
