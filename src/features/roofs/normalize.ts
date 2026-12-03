// Roof data upkeep: defaults when a plan loads (plans that never had roof
// planes — new plans, the sample, older files — get an automatic roof), and
// after every edit: the automatic roof follows the walls (when Auto Rebuild
// is on), dormers rebuild their little roofs, and skylights and dormers cut
// their openings in the planes they sit on.

import type { Vec2 } from '../../core/geometry';
import { migrationSourceVersion, registerWallMergeHook, type PlanData } from '../../core/model';
import { registerMigration, registerNormalizer, roomTypes } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import { rebuildAutoRoof } from './generate';
import { dormerGeometry, hostPlaneAt, skylightOutline } from './geom';
import { ROOF_DEFAULTS, roofSettings, type Dormer, type GableLine, type Skylight } from './types';

const finite = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x);
const isPt = (p: unknown): p is Vec2 => !!p && finite((p as Vec2).x) && finite((p as Vec2).y);

function validPlane(p: unknown): p is RoofPlane {
  const r = p as RoofPlane;
  return (
    !!r &&
    typeof r.id === 'string' &&
    typeof r.levelId === 'string' &&
    Array.isArray(r.outline) &&
    r.outline.length >= 3 &&
    r.outline.every(isPt) &&
    isPt(r.baseA) &&
    isPt(r.up) &&
    Math.hypot(r.up.x, r.up.y) > 1e-6 &&
    finite(r.baseHeight) &&
    finite(r.pitch)
  );
}

registerMigration((d) => {
  const raw = d as unknown as Record<string, unknown>;
  const hadPlanes = Array.isArray(raw.roofPlanes);
  const s = d.settings as unknown as Record<string, unknown>;
  for (const [k, v] of Object.entries(ROOF_DEFAULTS)) {
    if (k === 'autoRoof') continue;
    if (s[k] === undefined) s[k] = v;
  }
  if (!hadPlanes) {
    // A plan that never had a roof (new, sample) gets one automatically; a file
    // from the oldest format opens unchanged, as in Chief (Build Roof adds one).
    d.roofPlanes = [];
    if (s.autoRoof === undefined && migrationSourceVersion() !== 1) s.autoRoof = true;
  } else {
    d.roofPlanes = (raw.roofPlanes as unknown[]).filter(validPlane).map((p) => ({
      ...p,
      baseB: isPt(p.baseB) ? p.baseB : { x: p.baseA.x + p.up.y, y: p.baseA.y - p.up.x },
      thickness: finite(p.thickness) ? p.thickness : 9,
    }));
  }
  if (s.autoRoof === undefined) s.autoRoof = false;
  if (raw.gableLines !== undefined) d.gableLines = Array.isArray(raw.gableLines) ? (raw.gableLines as GableLine[]).filter((g) => g && typeof g.id === 'string' && typeof g.levelId === 'string' && isPt(g.a) && isPt(g.b)) : [];
  if (raw.skylights !== undefined) d.skylights = Array.isArray(raw.skylights) ? (raw.skylights as Skylight[]).filter((x) => x && typeof x.id === 'string' && isPt(x.center)) : [];
  if (raw.dormers !== undefined) d.dormers = Array.isArray(raw.dormers) ? (raw.dormers as Dormer[]).filter((x) => x && typeof x.id === 'string' && isPt(x.at)) : [];
});

// ---------------------------------------------------------------------------
// Automatic rebuild, only when its inputs change.

let cache: { sig: string; auto: string } | null = null;

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Everything the automatic roof depends on. */
function autoSignature(d: PlanData): string {
  const exteriorTypes = new Set(roomTypes.all().filter((t) => t.kind === 'exterior').map((t) => t.id));
  return JSON.stringify([
    d.levels.map((l) => [l.id, l.kind, r2(l.elevation), r2(l.height)]),
    d.walls.map((w) => [w.id, w.levelId, r2(w.a.x), r2(w.a.y), r2(w.b.x), r2(w.b.y), w.thickness, w.height, w.kind ?? '', w.noRoomDef ? 1 : 0, w.roof ?? 0]),
    d.roomTags.filter((t) => (t.type && exteriorTypes.has(t.type)) || t.roofOver !== undefined).map((t) => [t.levelId, r2(t.at.x), r2(t.at.y), t.roofOver ?? null]),
    roofSettings(d.settings),
    (d.roofPlanes ?? []).filter((p) => !p.auto && !p.dormerId).map((p) => [p.id, p.levelId, p.pitch, r2(p.baseHeight), p.outline.map((q) => [r2(q.x), r2(q.y)]), p.edited ? 1 : 0]),
    (d.gableLines ?? []).map((g) => [g.levelId, r2(g.a.x), r2(g.a.y), r2(g.b.x), r2(g.b.y), g.pitch ?? '', g.overhang ?? '']),
  ]);
}

const autoJson = (d: PlanData): string =>
  JSON.stringify(
    (d.roofPlanes ?? [])
      .filter((p) => p.auto)
      .map((p) => {
        const copy: Partial<RoofPlane> = { ...p };
        delete copy.holes;
        return copy;
      }),
  );

/** Rebuild the automatic roof now (Build Roof, Rebuild Roof). */
export function rebuildNow(d: PlanData): void {
  rebuildAutoRoof(d);
  cache = { sig: autoSignature(d), auto: autoJson(d) };
}

function autoRebuild(d: PlanData): void {
  const sig = autoSignature(d);
  if (cache && cache.sig === sig && cache.auto === autoJson(d)) return;
  rebuildAutoRoof(d);
  cache = { sig, auto: autoJson(d) };
}

// ---------------------------------------------------------------------------

/** Dormer roof planes and the openings of skylights and dormers. */
export function updateRoofChildren(d: PlanData): void {
  const rs = roofSettings(d.settings);
  const dormers = d.dormers ?? [];
  const skylights = d.skylights ?? [];
  let planes = (d.roofPlanes ?? []).filter((p) => !p.dormerId);
  const holes = new Map<string, Vec2[][]>();
  const addHole = (id: string, h: Vec2[]): void => {
    holes.set(id, [...(holes.get(id) ?? []), h.map((p) => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 }))]);
  };
  const dormerPlanes: RoofPlane[] = [];
  for (const dm of dormers) {
    const host = hostPlaneAt(planes, dm.levelId, dm.at, dm.planeId);
    if (!host) continue;
    if (dm.planeId !== host.id) dm.planeId = host.id;
    const g = dormerGeometry(dm, host, rs);
    if (!g) continue;
    g.planes.forEach((p, i) => dormerPlanes.push({ ...p, id: `${dm.id}_r${i + 1}`, levelId: dm.levelId, dormerId: dm.id }));
    addHole(host.id, g.hole);
  }
  for (const sk of skylights) {
    const host = hostPlaneAt(planes, sk.levelId, sk.center, sk.planeId);
    if (!host) continue;
    if (sk.planeId !== host.id) sk.planeId = host.id;
    addHole(host.id, skylightOutline(sk, host));
  }
  planes = planes.map((p) => {
    const h = [...(p.cutouts ?? []), ...(holes.get(p.id) ?? [])];
    if (!h.length) {
      if (!p.holes) return p;
      const copy = { ...p };
      delete copy.holes;
      return copy;
    }
    return { ...p, holes: h };
  });
  d.roofPlanes = [...planes, ...dormerPlanes];
}

// Collinear walls merged (Auto Merge Collinear Walls): planes clipped at or returning from the dropped wall are the
// merged wall's (the automatic roof is rebuilt from the walls anyway and keeps its planes' ids: generate.ts).
registerWallMergeHook((d, m) => {
  for (const p of d.roofPlanes ?? []) {
    if (p.clipWalls?.includes(m.droppedId)) p.clipWalls = [...new Set(p.clipWalls.map((id) => (id === m.droppedId ? m.kept.id : id)))];
    if (p.returnOf === m.droppedId) p.returnOf = m.kept.id;
  }
});

registerNormalizer((d) => {
  const levelIds = new Set(d.levels.map((l) => l.id));
  if (!Array.isArray(d.roofPlanes)) d.roofPlanes = [];
  d.roofPlanes = d.roofPlanes.filter((p) => levelIds.has(p.levelId) && p.outline.length >= 3);
  if (d.gableLines) {
    const openings = new Set(d.openings.map((o) => o.id));
    d.gableLines = d.gableLines.filter((g) => levelIds.has(g.levelId) && (!g.openingId || openings.has(g.openingId)));
  }
  if (d.skylights) d.skylights = d.skylights.filter((s) => levelIds.has(s.levelId));
  if (d.dormers) d.dormers = d.dormers.filter((s) => levelIds.has(s.levelId));
  if (roofSettings(d.settings).autoRoof) autoRebuild(d);
  updateRoofChildren(d);
});
