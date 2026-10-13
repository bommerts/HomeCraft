// The 3D build finds the walls' T-junctions once a level per build pass, not
// once per door or window: the cache key and the parts that stop at a T
// (pocket doors, raked tops) all read them, and a large plan has hundreds of
// openings, rebuilt while a drag runs. Counted by wrapping core/geometry
// teePoints, which every way of finding a T goes through.

import * as THREE from 'three';
import { describe, expect, it, vi } from 'vitest';
import type { PlanStore } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { bothForms, FIXTURES, fixtureApp, type PlanBuilder } from '../../core/tee-fixtures';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import './index';
import { openingFrame } from '../openings/index';
import { buildCacheStats, buildOpening3d } from './model3d';

const scans = vi.hoisted(() => ({ n: 0 }));
vi.mock('../../core/geometry', async (importOriginal) => {
  const m = await importOriginal<typeof import('../../core/geometry')>();
  return {
    ...m,
    teePoints: (...args: Parameters<typeof m.teePoints>) => {
      scans.n++;
      return m.teePoints(...args);
    },
  };
});

/** A fixture with its doors pocket and barn doors and every other window a box window (the parts that read the T's). */
const styled =
  (builder: PlanBuilder): PlanBuilder =>
  () => {
    const d = builder();
    d.openings.forEach((o, i) => {
      if (o.kind === 'door') Object.assign(o, { style: i % 2 ? 'door-barn' : 'door-pocket', openPct: 100 });
      else if (o.kind === 'window' && i % 2) o.style = 'window-box';
    });
    return d;
  };

/** One 3D build pass over every opening of the plan (`owner` suffix: a new cache key, so every opening is built anew). */
function buildPass(store: PlanStore, owner = ''): void {
  const app = fixtureApp(store);
  const ctx = {
    app,
    plan: store.data,
    store,
    add: (_m: THREE.Object3D) => {},
    mat: () => new THREE.MeshStandardMaterial(),
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: () => 0,
    floorHoles: () => [],
  } as unknown as Build3DContext;
  for (const o of store.data.openings) buildOpening3d(ctx, o, openingFrame(app, o)!, `${o.id}${owner}`);
}

describe.each(Object.keys(FIXTURES))('3D doors and windows find the T-junctions once a level a pass: %s', (name) => {
  it('whether the build reuses its cached parts or builds them anew', async () => {
    const { split, whole } = await bothForms(styled(FIXTURES[name]), { registries: false });
    for (const store of [split, whole]) {
      const levels = new Set(store.data.openings.map((o) => store.wall(o.wallId)!.levelId)).size;
      // A first pass warms the plan's own derived caches (rooms, sides).
      buildPass(store);
      const hits = buildCacheStats.hits;
      scans.n = 0;
      buildPass(store);
      expect(buildCacheStats.hits - hits).toBe(store.data.openings.length);
      expect(scans.n).toBeLessThanOrEqual(levels);
      const misses = buildCacheStats.misses;
      scans.n = 0;
      buildPass(store, '~');
      expect(buildCacheStats.misses - misses).toBe(store.data.openings.length);
      expect(scans.n).toBeLessThanOrEqual(levels);
    }
  });
});
