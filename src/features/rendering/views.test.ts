import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import type { App } from '../../core/app';
import { PlanStore, samplePlan } from '../../core/model';
import { ALTERNATE_TOOLS, newCameraIds } from './alternate';
import { featureEdges, hashFloats, sketchSegments } from './edges';
import { clampFor } from './pathtracer';
import { exposureFor, logAverage } from './exposure';
import { facingWallIds, type FacingWall } from './facing';
import { DEFAULT_RENDER, cycleTechnique, nowInZone, renderOf, sanitizePartial, sanitizeRender, techniqueDefaultsOf, techniqueInfo, TECHNIQUES } from './settings';
import { shadowPolygons, signedArea, simplifyClosed, traceOutlines } from './shadows';
import { isBenignProgramLog } from './quiet';
import { isMirrorMaterial, mirrorPlanes } from './reflections';
import { nearSide, sliceLabel, slicePlane, slicesOf } from './slider';
import { anglesOf, genericSunAngles, genericSunVector } from './sun';
import { ViewStates } from './viewstate';

/** A store and a fake view-tab system: enough of App for ViewStates. */
function fakeApp(): { app: App; tabs: { id: string; kind: string; camId?: string | null; active: boolean }[]; fire: () => void } {
  const store = new PlanStore();
  store.load(samplePlan());
  const listeners: (() => void)[] = [];
  const tabs = [{ id: 'plan', kind: 'plan', active: true }] as { id: string; kind: string; camId?: string | null; active: boolean }[];
  const app = {
    store,
    view3d: { acceptRevision: () => {} },
    views: {
      list: () => tabs,
      get active() {
        return tabs.find((t) => t.active)!;
      },
      onChange: (fn: () => void) => listeners.push(fn),
    },
  } as unknown as App;
  return { app, tabs, fire: () => listeners.forEach((f) => f()) };
}

function activate(t: ReturnType<typeof fakeApp>, id: string): void {
  for (const x of t.tabs) x.active = x.id === id;
  t.fire();
}

describe('per-view rendering settings', () => {
  it('keeps a technique per view: a section in Vector View, a camera in Standard', () => {
    const f = fakeApp();
    const vs = new ViewStates(f.app);
    f.tabs.push({ id: 'v1', kind: 'camera', camId: null, active: false }, { id: 'v2', kind: 'elevation', camId: null, active: false });
    activate(f, 'v2');
    vs.patch({ technique: 'lines', lineWidth: 2 });
    expect(vs.current().technique).toBe('lines');
    activate(f, 'v1');
    expect(vs.current().technique).toBe('standard');
    expect(vs.current().lineWidth).toBe(DEFAULT_RENDER.lineWidth);
    vs.patch({ shadows: false });
    activate(f, 'v2');
    expect(vs.current()).toMatchObject({ technique: 'lines', lineWidth: 2, shadows: true });
    // The plan view keeps showing the last 3D view's settings (the renderer is still live behind it).
    activate(f, 'plan');
    expect(vs.live.tabId).toBe('v2');
  });

  it('saves the settings of saved cameras in the plan, outside undo history', () => {
    const f = fakeApp();
    const vs = new ViewStates(f.app);
    f.app.store.commit((d) => (d.cameras = [{ id: 'c1', name: 'Camera 1', kind: 'perspective', position: { x: 0, y: 60, z: 0 }, target: { x: 10, y: 60, z: 0 }, fov: 55 }]));
    f.tabs.push({ id: 'v1', kind: 'camera', camId: 'c1', active: false });
    activate(f, 'v1');
    vs.patch({ technique: 'watercolor', sunlight: false });
    expect(f.app.store.data.renderViews?.c1).toMatchObject({ technique: 'watercolor', sunlight: false });
    f.app.store.undo();
    expect(f.app.store.data.renderViews?.c1?.technique).toBe('watercolor');
    // Save/load keeps them.
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify({ ...f.app.store.data, cameras: [{ id: 'c1', name: 'Camera 1', kind: 'perspective', position: { x: 0, y: 60, z: 0 }, target: { x: 1, y: 60, z: 0 }, fov: 55 }] })));
    expect(again.data.renderViews?.c1?.technique).toBe('watercolor');
  });

  it('moves an unsaved view’s settings onto the camera it is saved as', () => {
    const f = fakeApp();
    const vs = new ViewStates(f.app);
    f.tabs.push({ id: 'v1', kind: 'overview', camId: null, active: false });
    activate(f, 'v1');
    vs.patch({ technique: 'glass' });
    f.tabs[1].camId = 'saved1';
    f.fire();
    expect(f.app.store.data.renderViews?.saved1?.technique).toBe('glass');
    expect(vs.current().technique).toBe('glass');
  });

  it('starts new views with the default technique of their kind, and plan-wide values stay plan-wide', () => {
    const f = fakeApp();
    f.app.store.mutateWithoutHistory((d) => (d.rendering = { ...DEFAULT_RENDER, techniques: { elevation: 'lines' } }));
    const vs = new ViewStates(f.app);
    f.tabs.push({ id: 'v1', kind: 'elevation', camId: null, active: false });
    activate(f, 'v1');
    expect(vs.current().technique).toBe('lines');
    vs.patch({ nightLights: false });
    expect(renderOf(f.app.store.data).nightLights).toBe(false);
  });

  it('cancels a dialog by restoring the exact stored values', () => {
    const f = fakeApp();
    const vs = new ViewStates(f.app);
    f.tabs.push({ id: 'v1', kind: 'camera', camId: null, active: false });
    activate(f, 'v1');
    const before = vs.snapshot();
    vs.patch({ technique: 'duotone', duoTone: 0.9 });
    vs.restore(before);
    expect(vs.current().technique).toBe('standard');
  });
});

describe('render settings', () => {
  it('turns an older plan-wide technique into the default of every kind of view', () => {
    const plan = samplePlan();
    (plan as unknown as { rendering: unknown }).rendering = { technique: 'clay', sky: false };
    const store = new PlanStore();
    store.load(JSON.parse(JSON.stringify(plan)));
    expect(techniqueDefaultsOf(store.data)).toMatchObject({ camera: 'clay', overview: 'clay', elevation: 'clay' });
    // "sky: false" was the plain backdrop.
    expect(renderOf(store.data).backdrop).toBe('color');
  });

  it('sanitizes the new options and keeps only known keys of a view', () => {
    const r = sanitizeRender({ toneMapping: 'hable', hdAmplitude: 99, duoTone: -1, sunTilt: -120, sunDirection: 270, fStop: 0 } as never);
    expect(r).toMatchObject({ toneMapping: 'hable', hdAmplitude: 6, duoTone: 0, sunTilt: -90, sunDirection: -90, fStop: 0.5 });
    expect(sanitizePartial({ technique: 'nope', bogus: 1, nightLights: false } as never)).toEqual({ technique: 'standard' });
  });

  it('cycles techniques (Next / Previous Rendering Technique), skipping unavailable ones', () => {
    expect(cycleTechnique('standard', 1)).toBe('lines');
    expect(cycleTechnique('lines', 1, (id) => id !== 'pbr')).toBe('clay');
    expect(cycleTechnique('standard', -1)).toBe(TECHNIQUES[TECHNIQUES.length - 1].id);
    expect(techniqueInfo('pbr').letter).toBe('Ph');
    expect(TECHNIQUES.map((t) => t.letter).join('')).toBe('SVPhCGTWHD');
  });

  it('sets the sun to "now" in the plan’s time zone, not the computer’s', () => {
    // 2026-07-01 18:30 UTC: 1:30 PM in Chicago (CDT, UTC-5), 11:30 AM in Los Angeles (PDT).
    const t = Date.UTC(2026, 6, 1, 18, 30);
    expect(nowInZone(-6, true, () => true, t)).toEqual({ date: '2026-07-01', minutes: 13 * 60 + 30 });
    expect(nowInZone(-8, true, () => true, t)).toEqual({ date: '2026-07-01', minutes: 11 * 60 + 30 });
    expect(nowInZone(-8, false, () => true, t)).toEqual({ date: '2026-07-01', minutes: 10 * 60 + 30 });
    // Near midnight the plan's date can differ from UTC's.
    expect(nowInZone(10, false, () => false, Date.UTC(2026, 0, 1, 20, 0))).toEqual({ date: '2026-01-02', minutes: 6 * 60 });
  });
});

describe('generic sun angles (Chief: Tilt and Direction)', () => {
  it('points the light down at -90 tilt and round-trips', () => {
    const v = genericSunVector(-90, 0);
    expect(v.y).toBeCloseTo(1, 6);
    const w = genericSunVector(-30, 120);
    const back = genericSunAngles(w);
    expect(back.tilt).toBeCloseTo(-30, 1);
    expect(back.direction).toBeCloseTo(120, 1);
  });

  it('a light pointing right (direction 0) comes from the left of the plan', () => {
    const v = genericSunVector(-45, 0);
    expect(v.x).toBeLessThan(0);
    expect(Math.abs(v.z)).toBeLessThan(1e-9);
    // Azimuth from north (plan up): the sun is due west.
    expect(anglesOf(v, 0).azimuth).toBeCloseTo(270, 6);
    expect(anglesOf(v, 0).elevation).toBeCloseTo(45, 6);
  });
});

describe('automatic exposure and firefly clamp', () => {
  it('aims the log-average at middle grey and leaves dark scenes darker', () => {
    expect(exposureFor(Math.log(0.2))).toBeCloseTo(1, 6);
    expect(exposureFor(Math.log(0.05))).toBeCloseTo(4, 6);
    const night = exposureFor(Math.log(0.002));
    expect(night).toBeLessThan(0.2 / 0.002);
    expect(night).toBeGreaterThan(10);
  });

  it('ignores the brightest 2% (a window or a bulb) when averaging', () => {
    const px: number[] = [];
    for (let i = 0; i < 98; i++) px.push(0.1, 0.1, 0.1, 1);
    for (let i = 0; i < 2; i++) px.push(500, 500, 500, 1);
    expect(Math.exp(logAverage(px))).toBeCloseTo(0.1, 3);
  });

  it('clamps per-sample radiance relative to the scene brightness', () => {
    expect(clampFor(null)).toBe(8);
    expect(clampFor(Math.log(0.01))).toBeLessThan(1);
    expect(clampFor(Math.log(10))).toBe(16);
  });
});

describe('plan sun shadows', () => {
  function box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): number[] {
    const g = new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0).toNonIndexed();
    g.translate((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
    return Array.from(g.getAttribute('position').array as Float32Array);
  }

  it('casts a box’s shadow away from the sun with the right length', () => {
    // A 100" cube on the ground, sun due south (world +z) at 45°: the shadow runs 100" north (−z).
    const s = Math.SQRT1_2;
    const polys = shadowPolygons(box(0, 0, 0, 100, 100, 100), { x: 0, y: s, z: s }, 0, { cell: 2 });
    expect(polys.length).toBe(1);
    const p = polys[0];
    const ys = p.map((q) => q.y);
    expect(Math.min(...ys)).toBeCloseTo(-100, -1);
    expect(Math.max(...ys)).toBeCloseTo(100, -1);
    // Footprint plus the shadow: about 100 x 200.
    expect(Math.abs(signedArea(p))).toBeGreaterThan(100 * 200 * 0.9);
    expect(Math.abs(signedArea(p))).toBeLessThan(100 * 200 * 1.1);
    // Simplified: a handful of corners, not a staircase.
    expect(p.length).toBeLessThan(16);
  });

  it('has no shadow with the sun at or below the horizon', () => {
    expect(shadowPolygons(box(0, 0, 0, 10, 10, 10), { x: 0, y: -0.2, z: 1 }, 0)).toEqual([]);
    expect(shadowPolygons(box(0, 0, 0, 10, 10, 10), { x: 0, y: 0.02, z: 1 }, 0)).toEqual([]);
  });

  it('traces separate outlines for separate regions and drops holes', () => {
    const W = 10;
    const H = 6;
    const g = new Uint8Array(W * H);
    const fill = (i0: number, j0: number, i1: number, j1: number): void => {
      for (let j = j0; j < j1; j++) for (let i = i0; i < i1; i++) g[j * W + i] = 1;
    };
    fill(1, 1, 5, 5);
    g[2 * W + 2] = 0; // a hole
    fill(6, 1, 9, 3);
    const loops = traceOutlines(g, W, H);
    expect(loops.length).toBe(2);
    expect(loops.every((l) => signedArea(l) > 0)).toBe(true);
    expect(simplifyClosed([{ x: 0, y: 0 }, { x: 5, y: 0.01 }, { x: 10, y: 0 }, { x: 10, y: 10 }, { x: 0, y: 10 }], 0.5).length).toBe(4);
  });
});

describe('hide camera-facing exterior walls', () => {
  // A 20' square: walls with outward normals.
  const walls: FacingWall[] = [
    { id: 'n', a: { x: 0, y: 0 }, b: { x: 240, y: 0 }, out: { x: 0, y: -1 }, thickness: 6 },
    { id: 's', a: { x: 0, y: 240 }, b: { x: 240, y: 240 }, out: { x: 0, y: 1 }, thickness: 6 },
    { id: 'w', a: { x: 0, y: 0 }, b: { x: 0, y: 240 }, out: { x: -1, y: 0 }, thickness: 6 },
    { id: 'e', a: { x: 240, y: 0 }, b: { x: 240, y: 240 }, out: { x: 1, y: 0 }, thickness: 6 },
  ];
  it('hides the walls whose outside faces the camera', () => {
    expect([...facingWallIds(walls, { x: 120, y: 900 })]).toEqual(['s']);
    expect([...facingWallIds(walls, { x: -500, y: 900 })].sort()).toEqual(['s', 'w']);
  });
});

describe('cross section slider', () => {
  it('cuts from the model edge inward along each axis', () => {
    const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(400, 200, 300));
    const r = sanitizeRender({ sliceX: true, sliceXPos: 100, sliceZ: true, sliceZPos: 50 });
    const [px, pz] = slicesOf(r).map((s) => slicePlane(s, box));
    // three.js removes geometry where the signed distance is negative.
    expect(px.distanceToPoint(new THREE.Vector3(50, 0, 0))).toBeLessThan(0);
    expect(px.distanceToPoint(new THREE.Vector3(150, 0, 0))).toBeGreaterThan(0);
    expect(pz.distanceToPoint(new THREE.Vector3(0, 180, 0))).toBeLessThan(0);
    expect(pz.distanceToPoint(new THREE.Vector3(0, 120, 0))).toBeGreaterThan(0);
    const flip = slicePlane({ axis: 'y', position: 100, from: -1 }, box);
    expect(flip.distanceToPoint(new THREE.Vector3(0, 0, 250))).toBeLessThan(0);
    expect(flip.distanceToPoint(new THREE.Vector3(0, 0, 150))).toBeGreaterThan(0);
  });

  it('starts cutting from the side facing the camera, and names the direction', () => {
    const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(400, 200, 300));
    // A camera in front of the house (plan bottom, +z) cuts front to back; one on the left cuts left to right.
    expect(nearSide('y', box, { x: 200, z: 900 })).toBe(-1);
    expect(nearSide('y', box, { x: 200, z: -500 })).toBe(1);
    expect(nearSide('x', box, { x: -300, z: 150 })).toBe(1);
    expect(nearSide('x', box, { x: 900, z: 150 })).toBe(-1);
    expect(nearSide('z', box, { x: 0, z: 0 })).toBe(1);
    expect(sliceLabel('y', -1)).toBe('Front to Back');
    expect(sliceLabel('y', 1)).toBe('Back to Front');
    expect(sliceLabel('x', -1)).toBe('Right to Left');
    // From the front, a plane 100" in removes the part of the model nearest the camera.
    const p = slicePlane({ axis: 'y', position: 100, from: nearSide('y', box, { x: 200, z: 900 }) }, box);
    expect(p.distanceToPoint(new THREE.Vector3(200, 50, 280))).toBeLessThan(0);
    expect(p.distanceToPoint(new THREE.Vector3(200, 50, 20))).toBeGreaterThan(0);
  });
});

describe('alternate rendering technique', () => {
  it('finds the cameras a right-drag created and keeps the Alternate per kind of view', () => {
    expect(newCameraIds(new Set(['a', 'b']), [{ id: 'a' }, { id: 'b' }, { id: 'c' }])).toEqual(['c']);
    expect(newCameraIds(new Set(['a']), [{ id: 'a' }])).toEqual([]);
    expect(ALTERNATE_TOOLS.camera).toBe('cameraAlt');
    expect(ALTERNATE_TOOLS.section).toBe('elevationAlt');
    // Overviews have no Alternate gesture (Chief: "With the exception of overviews").
    expect(Object.keys(ALTERNATE_TOOLS)).not.toContain('overview');
  });

  it('stores the Alternate on the new camera only', () => {
    const t = fakeApp();
    const vs = new ViewStates(t.app);
    t.app.store.commit((d) => {
      d.cameras = [
        { id: 'c1', name: 'Camera 1', kind: 'perspective', position: { x: 0, y: 60, z: 0 }, target: { x: 100, y: 60, z: 0 }, fov: 55 },
        { id: 'c2', name: 'Camera 2', kind: 'perspective', position: { x: 0, y: 60, z: 0 }, target: { x: 100, y: 60, z: 0 }, fov: 55 },
      ];
    });
    vs.patchCamera('c2', { technique: techniqueDefaultsOf(t.app.store.data).cameraAlt });
    expect(vs.cameraSettings('c2').technique).toBe('pbr');
    expect(vs.cameraSettings('c1').technique).toBe('standard');
  });
});

describe('reflections in mirrors', () => {
  it('recognises mirror materials', () => {
    const mirror = new THREE.MeshStandardMaterial({ metalness: 0.85, roughness: 0.03 });
    mirror.name = 'mirror';
    expect(isMirrorMaterial(mirror)).toBe(true);
    expect(isMirrorMaterial(new THREE.MeshStandardMaterial({ metalness: 1, roughness: 0.02 }))).toBe(true);
    expect(isMirrorMaterial(new THREE.MeshStandardMaterial({ metalness: 0.6, roughness: 0.3 }))).toBe(false);
    expect(isMirrorMaterial(new THREE.MeshStandardMaterial({ metalness: 1, roughness: 0.02, transparent: true }))).toBe(false);
  });

  it('finds the two faces of a thin mirror box, not its edges', () => {
    // A 30" x 40" mirror, 0.1" thick, facing +z at z = 10.
    const geo = new THREE.BoxGeometry(30, 40, 0.1).toNonIndexed();
    geo.translate(100, 60, 10);
    const planes = mirrorPlanes(geo.getAttribute('position').array);
    expect(planes.length).toBe(2);
    const front = planes.find((p) => p.normal.z > 0.9)!;
    expect(front.center.z).toBeCloseTo(10.05, 3);
    expect(front.center.x).toBeCloseTo(100, 3);
    expect(front.width).toBeCloseTo(30, 3);
    expect(front.height).toBeCloseTo(40, 3);
    // Vertical faces keep "up" in the plane (u horizontal, v vertical).
    expect(Math.abs(front.v.y)).toBeCloseTo(1, 3);
    expect(planes.some((p) => p.normal.z < -0.9)).toBe(true);
  });
});

describe('console', () => {
  it('recognises benign Direct3D shader compiler logs only', () => {
    expect(isBenignProgramLog('C:\\fakepath(100,1-6): warning X4000: use of potentially uninitialized variable (dyn_index_vec3_int)\n\n')).toBe(true);
    expect(isBenignProgramLog('C:\\fakepath(10,1): warning X3557: loop only executes for 1 iteration(s)\nC:\\fakepath(3,1): warning X4000: x')).toBe(true);
    expect(isBenignProgramLog('ERROR: 0:12: undeclared identifier')).toBe(false);
    expect(isBenignProgramLog('warning X4000: a\nerror X3004: undeclared identifier')).toBe(false);
    expect(isBenignProgramLog('')).toBe(false);
  });
});

describe('edges, cached and hand drawn', () => {
  it('hashes identical geometry the same and different geometry differently', () => {
    const a = new Float32Array([0, 1, 2, 3, 4, 5]);
    expect(hashFloats(a)).toBe(hashFloats(new Float32Array([0, 1, 2, 3, 4, 5])));
    expect(hashFloats(a)).not.toBe(hashFloats(new Float32Array([0, 1, 2, 3, 4, 5.001])));
  });

  it('finds the 12 edges of a box with the numeric-key grouping', () => {
    const g = new THREE.BoxGeometry(10, 10, 10).toNonIndexed();
    expect(featureEdges(g.getAttribute('position').array as Float32Array).length / 6).toBe(12);
  });

  it('turns each edge into overshooting, slightly wavy strokes', () => {
    const segs = [0, 0, 0, 120, 0, 0];
    const straight = sketchSegments(segs, { extend: 0, amplitude: 0, frequency: 0, doubleStroke: false });
    expect(straight.length).toBe(6);
    const sketch = sketchSegments(segs, { extend: 4, amplitude: 1, frequency: 2, seed: 7 });
    let minX = Infinity;
    let maxX = -Infinity;
    let maxOff = 0;
    for (let i = 0; i < sketch.length; i += 3) {
      minX = Math.min(minX, sketch[i]);
      maxX = Math.max(maxX, sketch[i]);
      maxOff = Math.max(maxOff, Math.hypot(sketch[i + 1], sketch[i + 2]));
    }
    expect(minX).toBeLessThan(0);
    expect(maxX).toBeGreaterThan(120);
    expect(maxOff).toBeGreaterThan(0.05);
    expect(maxOff).toBeLessThan(3);
    // Deterministic: the same seed draws the same strokes (no flicker on redraw).
    expect(sketchSegments(segs, { extend: 4, amplitude: 1, frequency: 2, seed: 7 })).toEqual(sketch);
  });
});
