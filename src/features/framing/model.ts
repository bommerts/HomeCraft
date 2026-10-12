// Builds the whole framing model (walls, floors, ceilings, roofs) from the
// plan, cached by store revision so the plan drawer, the 3D builder, the
// estimator and the property panels share one computation.
//
// Like Chief Architect's Build Framing dialog, each assembly (floor, ceiling,
// wall, roof) either rebuilds automatically — its framing is generated from
// the model whenever it is needed — or keeps the framing it was last built
// with: stored members (PlanData.framingMembers) that are selected and edited
// one by one. Retained walls, platforms and roof planes always keep theirs.
// Drawn framing (manual members, blocking runs, trusses) is added on top.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { pointInPolygon, type Vec2 } from '../../core/geometry';
import type { Level, PlanStore, Wall } from '../../core/model';
import { entityTypes, floorHoleSources, type Build3DContext } from '../../core/registry';
import type { EntityRef } from '../../core/drawing';
import { wallHooks } from '../walls/index';
import { drawnMembers, resolveDrawn } from './drawn';
import { frameFloorsAndCeilings, type Bay } from './floors';
import { assemblyOf, type FramingModel, type Member } from './members';
import { isRetained, memberOf, storedOf } from './objects';
import { frameRoofs } from './roofs';
import { framingSettings, type FramingSettings } from './settings';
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

const ROOF_ENTITY_IDS = ['roofPlane', 'roof-plane', 'roof'];

/** Framing generated from the model for every assembly (no Build Framing settings applied, no stored or drawn framing). */
export interface DerivedFraming extends FramingModel {
  bays: Map<string, Bay[]>;
}

/** Generate the automatic framing of the whole plan (no caching). `app` enables floor holes, roof-plane refs and wall top profiles. */
export function deriveFraming(store: PlanStore, app?: App): DerivedFraming {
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

  const model: DerivedFraming = { members: [], notes: [], platforms: [], roofAreas: [], trusses: [], bays: new Map() };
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
  model.bays = floors.bays;
  return model;
}

/** Is an owner's automatic framing generated live (its assembly rebuilds automatically and it is not retained)? */
export function isLive(store: PlanStore, s: FramingSettings, owner: string | undefined): boolean {
  const a = assemblyOf(owner);
  if (!a) return true;
  return s.framingAuto[a] && !isRetained(store.data, owner!);
}

/** Truss counts for the materials list, from the bottom chords that carry a truss description. */
function trussTally(members: Member[]): { label: string; span: number; count: number }[] {
  const out: { label: string; span: number; count: number }[] = [];
  for (const m of members) {
    if (!m.truss) continue;
    const row = out.find((x) => x.label === m.truss!.label);
    if (row) row.count += 1;
    else out.push({ label: m.truss.label, span: m.truss.span, count: 1 });
  }
  return out;
}

/** The plan's framing: live automatic framing, stored framing and drawn framing. */
export function buildFraming(store: PlanStore, app?: App, derived: DerivedFraming = deriveFraming(store, app)): FramingModel & { bays: Map<string, Bay[]> } {
  const s = framingSettings(store.data.settings);
  const stored = new Set(storedOf(store.data).map((m) => m.owner));
  const live = (owner: string | undefined): boolean => {
    const a = assemblyOf(owner);
    if (!a) return true;
    if (!s.framingAuto[a]) return false;
    // A retained owner with nothing stored (a wall split off a retained one) keeps rebuilding.
    return !isRetained(store.data, owner!) || !stored.has(owner);
  };
  const members: Member[] = derived.members.filter((m) => live(m.owner));
  const storedOwners = new Set<string>();
  for (const sm of storedOf(store.data)) {
    try {
      if (!sm.owner) members.push(resolveDrawn(store, s, sm));
      else if (!live(sm.owner)) {
        members.push(memberOf(sm));
        storedOwners.add(sm.owner);
      }
    } catch (err) {
      console.error('Framing member failed', err);
    }
  }
  try {
    members.push(...drawnMembers(store, s, members));
  } catch (err) {
    console.error('Drawn framing failed', err);
  }
  const has = (owner: string | undefined): boolean => !owner || live(owner) || storedOwners.has(owner);
  return {
    members,
    notes: derived.notes.filter((n) => has(n.owner)),
    platforms: derived.platforms.filter((p) => has(`floor:${p.levelId}`)),
    roofAreas: derived.roofAreas,
    trusses: trussTally(members),
    bays: derived.bays,
  };
}

const cache = new WeakMap<PlanStore, { revision: number; data: unknown; model: FramingModel & { bays: Map<string, Bay[]> }; derived: DerivedFraming }>();

function cached(app: App): { model: FramingModel & { bays: Map<string, Bay[]> }; derived: DerivedFraming } {
  const store = app.store;
  const hit = cache.get(store);
  if (hit && hit.revision === store.revision && hit.data === store.data) return hit;
  let derived: DerivedFraming;
  let model: FramingModel & { bays: Map<string, Bay[]> };
  try {
    derived = deriveFraming(store, app);
    model = buildFraming(store, app, derived);
  } catch (err) {
    console.error('Framing failed', err);
    derived = { members: [], notes: [], platforms: [], roofAreas: [], trusses: [], bays: new Map() };
    model = { ...derived };
  }
  const entry = { revision: store.revision, data: store.data, model, derived };
  cache.set(store, entry);
  return entry;
}

/** The framing model for the current plan, rebuilt only when the plan changes. */
export function framingModel(app: App): FramingModel & { bays: Map<string, Bay[]> } {
  return cached(app).model;
}

/** The automatic framing of every assembly for the current plan (what Build Framing would build now). */
export function derivedFraming(app: App): DerivedFraming {
  return cached(app).derived;
}
