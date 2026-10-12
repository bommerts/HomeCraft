// Test helpers for the ceilings and structure features: a minimal App over a
// real PlanStore (no DOM) and a Build3DContext that collects meshes.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { PlanStore, samplePlan, type PlanData } from '../../core/model';
import type { Build3DContext, MeshMeta } from '../../core/registry';

export function fakeApp(data: PlanData = samplePlan()): App {
  const store = new PlanStore();
  store.load(data);
  const app = {
    store,
    levelId: store.data.levels.find((l) => l.kind === 'floor')?.id ?? store.data.levels[0].id,
    editor: { zoom: 1 },
    prefs: { get: () => undefined },
    selection: [] as { type: string; id: string }[],
    select(sel: { type: string; id: string } | { type: string; id: string }[] | null) {
      app.selection = sel === null ? [] : Array.isArray(sel) ? sel : [sel];
    },
    ui: { toast() {}, refreshPanels() {} },
  };
  return app as unknown as App;
}

export type FakeCtx = Build3DContext & { meshes: THREE.Mesh[] };

export function fakeCtx(app: App): FakeCtx {
  const meshes: THREE.Mesh[] = [];
  const add = (obj: THREE.Object3D, meta: MeshMeta): void => {
    obj.traverse((o) => {
      if ((o as THREE.Mesh).isMesh) {
        Object.assign(o.userData, meta);
        meshes.push(o as THREE.Mesh);
      }
    });
  };
  return {
    app,
    plan: app.store.data,
    store: app.store,
    shared: new Map(),
    meshes,
    add,
    mat: () => new THREE.MeshBasicMaterial(),
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: (id: string) => app.store.elevation(id),
    floorHoles: () => [],
  } as unknown as FakeCtx;
}
