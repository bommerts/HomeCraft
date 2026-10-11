// Builds the whole framing model (walls, floors, ceilings, roofs) from the
// plan, cached by store revision so the plan drawer, the 3D builder, the
// estimator and the property panels share one computation.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import type { Level, PlanStore, Wall } from '../../core/model';
import { entityTypes, floorHoleSources, type Build3DContext } from '../../core/registry';
import type { EntityRef } from '../../core/drawing';
import { wallHooks } from '../walls/index';
import { frameFloorsAndCeilings } from './floors';
import type { FramingModel } from './members';
import { frameRoofs } from './roofs';
import { framingSettings } from './settings';
import { frameWalls, type TopProfile } from './walls';

let stubMaterial: THREE.Material | null = null;

/** A minimal build context so wall top-profile hooks (gable walls under roofs) can be asked outside a 3D build. */
function stubContext(app: App | undefined, store: PlanStore, holes: (levelId: string) => Vec2[][]): Build3DContext {
  return {
    app: app as App,
    plan: store.data,
    store,
    shared: new Map(),
    add() {},
    mat: () => (stubMaterial ??= new THREE.MeshBasicMaterial()),
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: (id) => store.elevation(id),
    floorHoles: holes,
  };
}

const ROOF_ENTITY_IDS = ['roof-plane', 'roofPlane', 'roof'];

/** Generate framing for the whole plan (no caching). `app` enables floor holes, roof-plane refs and wall top profiles. */
export function buildFraming(store: PlanStore, app?: App): FramingModel {
  const s = framingSettings(store.data.settings);
  const holesFor = (level: Level): Vec2[][] => {
    if (!app) return [];
    const out: Vec2[][] = [];
    for (const src of floorHoleSources.all()) {
      try {
        out.push(...src.holes(app, level));
      } catch (err) {
        console.error(`Floor holes "${src.id}" failed`, err);
      }
    }
    return out;
  };
  const ctx = stubContext(app, store, (id) => {
    const l = store.level(id);
    return l ? holesFor(l) : [];
  });
  const profile = (w: Wall): TopProfile => {
    for (const hook of wallHooks.topProfile) {
      try {
        const r = hook(ctx, w);
        if (r && r.length) return r;
      } catch (err) {
        console.error('Wall top profile hook failed', err);
      }
    }
    return null;
  };
  const planeRef = (id: string): EntityRef | undefined => {
    if (!app) return undefined;
    for (const t of ROOF_ENTITY_IDS) {
      const et = entityTypes.get(t);
      try {
        if (et && et.exists(app, id)) return { type: t, id };
      } catch {
        // ignore
      }
    }
    return undefined;
  };

  const model: FramingModel = { members: [], notes: [], platforms: [], roofAreas: [], trusses: [] };
  for (const level of store.data.levels) model.members.push(...frameWalls(store, level.id, { settings: s, profile: app ? profile : undefined }));
  const roofs = frameRoofs(store, s, { planeRef });
  const floors = frameFloorsAndCeilings(store, s, {
    holes: holesFor,
    trussCovered: (level, p) => roofs.trussPlanes.some((pl) => pl.levelId === level.id && pointInPolygon(p, pl.outline)),
  });
  model.members.push(...floors.members, ...roofs.members);
  model.notes.push(...floors.notes, ...roofs.notes);
  model.platforms.push(...floors.platforms);
  model.roofAreas.push(...roofs.roofAreas);
  model.trusses.push(...roofs.trusses);
  return model;
}

const cache = new WeakMap<PlanStore, { revision: number; data: unknown; model: FramingModel }>();

/** The framing model for the current plan, rebuilt only when the plan changes. */
export function framingModel(app: App): FramingModel {
  const store = app.store;
  const hit = cache.get(store);
  if (hit && hit.revision === store.revision && hit.data === store.data) return hit.model;
  let model: FramingModel;
  try {
    model = buildFraming(store, app);
  } catch (err) {
    console.error('Framing failed', err);
    model = { members: [], notes: [], platforms: [], roofAreas: [], trusses: [] };
  }
  cache.set(store, { revision: store.revision, data: store.data, model });
  return model;
}
