// Test helper (only for *.test.ts): wall tops compared by where they are, for
// the parity tests of whole walls at T-junctions (core/tee-fixtures.ts). A
// whole wall and the pieces of a split one are different walls, so the tops
// are sampled at plan points along the walls, away from wall ends, where a
// top may step from one wall (or stretch) to the next.

import type { App } from '../../core/app';
import { closestOnSegment, dist, dot, norm, sub, type Vec2 } from '../../core/geometry';
import type { PlanStore, Wall } from '../../core/model';
import { ptKey } from '../../core/tee-fixtures';
import { wallHooks, type WallProfilePoint } from '../walls/index';
import { profileAt } from './geom';
import { fakeCtx } from './test-kit';

export interface TopSample {
  levelId: string;
  p: Vec2;
}

/** Points every 4" along every wall of every level, at least 1.5" from any wall end. */
export function wallTopSamples(store: PlanStore): TopSample[] {
  const out: TopSample[] = [];
  for (const level of store.data.levels) {
    const walls = store.wallsOn(level.id);
    const ends = walls.flatMap((w) => [w.a, w.b]);
    for (const w of walls) {
      const L = dist(w.a, w.b);
      const u = norm(sub(w.b, w.a));
      for (let s = 2; s < L - 1; s += 4) {
        const p = { x: w.a.x + u.x * s, y: w.a.y + u.y * s };
        if (!ends.some((e) => dist(e, p) < 1.5)) out.push({ levelId: level.id, p });
      }
    }
  }
  return out;
}

/**
 * The walls' tops at plan points (absolute heights, to 0.01"), as the walls
 * builder makes them: the first wallHooks.topProfile hook that answers, else
 * the flat top. Keyed `<levelId>|<point>`; NaN where no wall runs.
 */
export function wallTopsAt(app: App, points: TopSample[]): Record<string, number> {
  const ctx = fakeCtx(app);
  const profiles = new Map<string, WallProfilePoint[] | null>();
  const profile = (w: Wall): WallProfilePoint[] | null => {
    if (!profiles.has(w.id)) {
      let prof: WallProfilePoint[] | null = null;
      for (const hook of wallHooks.topProfile) {
        prof = hook(ctx, w);
        if (prof && prof.length) break;
      }
      profiles.set(w.id, prof && prof.length ? [...prof].sort((a, b) => a.s - b.s) : null);
    }
    return profiles.get(w.id) ?? null;
  };
  const out: Record<string, number> = {};
  for (const { levelId, p } of points) {
    const w = app.store.wallsOn(levelId).find((x) => closestOnSegment(p, x.a, x.b).d < 0.01 && dist(p, x.a) > 0.5 && dist(p, x.b) > 0.5);
    let y = NaN;
    if (w) {
      const prof = profile(w);
      y = prof ? profileAt(prof, dot(sub(p, w.a), norm(sub(w.b, w.a)))) : app.store.elevation(levelId) + w.height;
    }
    out[`${levelId}|${ptKey(p)}`] = Math.round(y * 100) / 100;
  }
  return out;
}

/** Where two sets of tops differ by more than `tol` (0.02": rounding), as `point: a vs b`; empty when they agree. */
export function topsDiffer(a: Record<string, number>, b: Record<string, number>, tol = 0.02): string[] {
  const out: string[] = [];
  for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
    const x = a[k];
    const y = b[k];
    if (!(Math.abs(x - y) <= tol) && !(Number.isNaN(x) && Number.isNaN(y))) out.push(`${k}: ${x} vs ${y}`);
  }
  return out;
}
