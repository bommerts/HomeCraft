// Library (catalog) objects: furniture, fixtures, appliances and anything
// else registered with registerCatalogItem. This module provides the 'object'
// entity type (move/rotate/resize/copy), its properties, the plan drawer, the
// 3D builder with the ModelKit, the place-object tool and the Library panel.

import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { App } from './app';
import { DrawingBuilder, frame, type Prim } from './drawing';
import { add, closestOnSegment, dot, norm, perp, scale, sub, type Vec2 } from './geometry';
import { clone, newId, type PlacedObject } from './model';
import { renderThumbnail } from './render2d';
import {
  catalog,
  registerBuilder3D,
  registerCatalogItem,
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerProps,
  registerSidePanel,
  registerTool,
  type CatalogItem,
  type Field,
  type Handle,
  type LightSpec,
  type MeshMeta,
  type ModelKit,
  wallKindOf,
} from './registry';
import { applyWorldUVs, type BuildContext } from './build3d';
import { onMaterialsChanged } from './materials';
import { setPlacingSource } from './view3d-nav';
import { formatLength } from './units';

registerLayer({ id: 'objects', name: 'Furniture & Objects', group: 'Interior', order: 50, has3d: true });

const obj = (app: App, id: string): PlacedObject | undefined => app.store.object(id);
const find = (d: { objects: PlacedObject[] }, id: string): PlacedObject | undefined => d.objects.find((o) => o.id === id);

/** Unit vectors of an object's local axes in plan coordinates. */
function axes(o: PlacedObject): { ux: Vec2; uy: Vec2 } {
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return { ux: { x: c, y: s }, uy: { x: -s, y: c } };
}

function rotateAbout(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const dx = p.x - about.x;
  const dy = p.y - about.y;
  return { x: about.x + dx * c - dy * s, y: about.y + dx * s + dy * c };
}

function normAngle(a: number): number {
  const TAU = Math.PI * 2;
  let r = a % TAU;
  if (r > Math.PI) r -= TAU;
  if (r <= -Math.PI) r += TAU;
  return Math.abs(r) < 1e-9 ? 0 : r;
}

// ---------------------------------------------------------------------------
// Entity type

registerEntityType({
  id: 'object',
  title(app, id) {
    const o = obj(app, id);
    if (!o) return 'Object';
    return o.label || catalog.get(o.catalogId)?.name || 'Object';
  },
  exists: (app, id) => !!obj(app, id),
  levelOf: (app, id) => obj(app, id)?.levelId,
  remove(d, id) {
    d.objects = d.objects.filter((o) => o.id !== id);
  },
  translate(d, id, delta) {
    const o = find(d, id);
    if (!o) return;
    o.x += delta.x;
    o.y += delta.y;
  },
  rotate(d, id, angle, about) {
    const o = find(d, id);
    if (!o) return;
    const p = rotateAbout({ x: o.x, y: o.y }, about, angle);
    o.x = Math.round(p.x * 1000) / 1000;
    o.y = Math.round(p.y * 1000) / 1000;
    o.rotation = normAngle(o.rotation + angle);
  },
  copy: (app, id) => obj(app, id),
  paste(d, data, levelId, delta) {
    const src = data as PlacedObject;
    if (!src || typeof src !== 'object' || !src.catalogId) return null;
    const o: PlacedObject = { ...clone(src), id: newId('obj'), levelId, x: src.x + delta.x, y: src.y + delta.y };
    d.objects.push(o);
    return o.id;
  },
  handles(app, id) {
    const o = obj(app, id);
    if (!o) return [];
    const { ux, uy } = axes(o);
    const c = { x: o.x, y: o.y };
    const hs: Handle[] = [];
    const rotP = add(c, scale(uy, o.depth / 2 + 18 / Math.max(app.editor.zoom, 0.05) + 6));
    hs.push({
      p: rotP,
      kind: 'rotate',
      cursor: 'grab',
      drag: () => ({
        move(p, e) {
          const o2 = find(app.store.data, id);
          if (!o2) return;
          let a = Math.atan2(p.y - o2.y, p.x - o2.x) - Math.PI / 2;
          // Chief hold keys: Ctrl = free rotation, Shift = 45 deg, default = 15 deg when Angle Snaps are on.
          if (!e.ctrl && (e.shift || app.prefs.get('snapAngles') !== false)) {
            const step = e.shift ? Math.PI / 4 : Math.PI / 12;
            a = Math.round(a / step) * step;
          }
          o2.rotation = normAngle(a);
        },
      }),
    });
    // Edge handles: drag one side, the opposite side stays put.
    const edge = (axis: 'x' | 'y', sign: 1 | -1): Handle => {
      const u = axis === 'x' ? ux : uy;
      const size = axis === 'x' ? o.width : o.depth;
      return {
        p: add(c, scale(u, (sign * size) / 2)),
        kind: 'edge',
        cursor: 'ew-resize',
        drag: () => {
          const start = { x: o.x, y: o.y, size };
          const fixed = add({ x: start.x, y: start.y }, scale(u, (-sign * size) / 2));
          return {
            move(p) {
              const o2 = find(app.store.data, id);
              if (!o2) return;
              const along = Math.max(1, Math.round(sign * dot(sub(p, fixed), u)));
              const center = add(fixed, scale(u, (sign * along) / 2));
              if (axis === 'x') o2.width = along;
              else o2.depth = along;
              o2.x = center.x;
              o2.y = center.y;
            },
          };
        },
      };
    };
    hs.push(edge('x', 1), edge('x', -1), edge('y', 1), edge('y', -1));
    return hs;
  },
  overlay(app, id, d) {
    const o = obj(app, id);
    if (!o) return;
    const { ux, uy } = axes(o);
    const c = { x: o.x, y: o.y };
    const px = 1 / Math.max(app.editor.zoom, 0.05);
    const dimColor = '#2f7de1';
    // Width along the back, depth along the right side.
    const back = add(c, scale(uy, -o.depth / 2 - 14 * px));
    const a = add(back, scale(ux, -o.width / 2));
    const b = add(back, scale(ux, o.width / 2));
    d.line(a, b, { color: dimColor });
    d.text(add(back, scale(uy, -1 * px)), formatLength(o.width), { px: 11, color: dimColor, bg: 'rgba(255,255,255,0.9)', bold: true });
    const side = add(c, scale(ux, o.width / 2 + 14 * px));
    d.line(add(side, scale(uy, -o.depth / 2)), add(side, scale(uy, o.depth / 2)), { color: dimColor });
    d.text(side, formatLength(o.depth), { px: 11, color: dimColor, bg: 'rgba(255,255,255,0.9)', bold: true });
  },
});

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'object',
  type: 'object',
  order: 0,
  sections(app, ref) {
    const o = obj(app, ref.id);
    if (!o) return null;
    const item = catalog.get(o.catalogId);
    const edit = (fn: (x: PlacedObject) => void): void =>
      app.store.commit((d) => {
        const x = find(d, o.id);
        if (x) fn(x);
      });
    const fields: Field[] = [
      { kind: 'info', label: 'Library item', value: item ? `${item.name} (${item.category})` : `Unknown (${o.catalogId})` },
      { kind: 'text', label: 'Label', value: o.label ?? '', set: (v) => edit((x) => (x.label = v.trim() || undefined)) },
      { kind: 'length', label: 'Width', value: o.width, min: 0.5, set: (v) => edit((x) => (x.width = v)) },
      { kind: 'length', label: 'Depth', value: o.depth, min: 0.5, set: (v) => edit((x) => (x.depth = v)) },
      { kind: 'length', label: 'Height', value: o.height, min: 0.5, set: (v) => edit((x) => (x.height = v)) },
      { kind: 'length', label: 'Elevation', value: o.elevation, set: (v) => edit((x) => (x.elevation = v)) },
      { kind: 'angle', label: 'Rotation', value: (normAngle(o.rotation) * 180) / Math.PI, set: (v) => edit((x) => (x.rotation = normAngle((v * Math.PI) / 180))) },
      { kind: 'checkbox', label: 'Mirrored', value: !!o.mirrored, set: (v) => edit((x) => (x.mirrored = v || undefined)) },
    ];
    if (item?.props) {
      try {
        fields.push(...item.props(app, o));
      } catch (err) {
        console.error(err);
      }
    }
    fields.push({ kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() });
    return { title: item?.name ?? 'Object', fields, order: 0 };
  },
});

// ---------------------------------------------------------------------------
// Plan symbols

/** Draw an object's symbol (or a placeholder) into a builder. */
export function drawObjectSymbol(d: DrawingBuilder, o: PlacedObject, item: CatalogItem | undefined): void {
  const local = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  if (!item) {
    const w = o.width / 2;
    const h = o.depth / 2;
    d.polygon([local({ x: -w, y: -h }), local({ x: w, y: -h }), local({ x: w, y: h }), local({ x: -w, y: h })], {
      fill: 'rgba(255,255,255,0.6)',
      stroke: { color: '#b45309', dash: [4, 3] },
    });
    d.text({ x: o.x, y: o.y }, '?', { size: Math.min(o.width, o.depth) * 0.5, color: '#b45309', bold: true });
    return;
  }
  item.symbol(d, o, local);
}

registerDrawer({
  id: 'objects',
  order: 50,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const o of app.store.objectsOn(level.id)) {
      const item = catalog.get(o.catalogId);
      d.with({ layer: item?.layer ?? 'objects', ref: { type: 'object', id: o.id }, pick: 2 }, () => {
        try {
          drawObjectSymbol(d, o, item);
        } catch (err) {
          console.error(`Symbol for ${o.catalogId} failed`, err);
          drawObjectSymbol(d, o, undefined);
        }
        if (o.label) d.text({ x: o.x, y: o.y }, o.label, { size: 5, color: '#4b4840' });
      });
    }
  },
});

/** A plain outline symbol for simple items: a rectangle, optionally with an X. */
export function boxSymbol(d: DrawingBuilder, o: PlacedObject, local: (p: Vec2) => Vec2, opts: { cross?: boolean; fill?: string } = {}): void {
  const w = o.width / 2;
  const h = o.depth / 2;
  const pts = [local({ x: -w, y: -h }), local({ x: w, y: -h }), local({ x: w, y: h }), local({ x: -w, y: h })];
  d.polygon(pts, { fill: opts.fill ?? '#ffffff', stroke: { color: '#4b4840', width: 1 } });
  if (opts.cross) {
    d.line(pts[0], pts[2], { color: '#9a958a', width: 0.75 });
    d.line(pts[1], pts[3], { color: '#9a958a', width: 0.75 });
  }
}

// ---------------------------------------------------------------------------
// 3D

/**
 * The ModelKit for one placed object. Every primitive it makes carries its
 * material surface key (`<objectId>:<slot>`) in userData.surface so the
 * material painter can repaint that slot.
 */
function makeKit(ctx: BuildContext, o: PlacedObject, item: CatalogItem): ModelKit {
  const mat = (slot: string): THREE.Material => ctx.mat(`${o.id}:${slot}`, item.slots?.[slot] ?? 'default');
  const part = (geo: THREE.BufferGeometry, slot: string): THREE.Mesh => {
    const m = new THREE.Mesh(geo, mat(slot));
    m.userData.surface = `${o.id}:${slot}`;
    return m;
  };
  return {
    THREE,
    mat,
    box(w, h, dd, x, y, z, slot) {
      const m = part(new THREE.BoxGeometry(Math.max(w, 0.01), Math.max(h, 0.01), Math.max(dd, 0.01)), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder(rTop, rBottom, h, x, y, z, slot, segments = 24) {
      const m = part(new THREE.CylinderGeometry(rTop, rBottom, Math.max(h, 0.01), segments), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere(r, x, y, z, slot) {
      const m = part(new THREE.SphereGeometry(r, 20, 14), slot);
      m.position.set(x, y, z);
      return m;
    },
    extrude(outline, depth, z, slot) {
      const shape = new THREE.Shape(outline.map((p) => new THREE.Vector2(p.x, p.y)));
      const geo = new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: false });
      geo.translate(0, 0, z);
      return part(geo, slot);
    },
    lathe(profile, slot, segments = 32) {
      return part(new THREE.LatheGeometry(profile.map((p) => new THREE.Vector2(p.x, p.y)), segments), slot);
    },
    group(...children) {
      const g = new THREE.Group();
      for (const c of children) g.add(c);
      return g;
    },
  };
}

/** Convert lumens to a three.js point-light intensity for a scene in inches. */
export function lumensToIntensity(lumens: number): number {
  const candela = lumens / (4 * Math.PI);
  return candela * 39.37 * 39.37 * 0.02;
}

function makeLight(spec: LightSpec): THREE.Light {
  const color = new THREE.Color(spec.color ?? '#fff1dc');
  const intensity = lumensToIntensity(spec.lumens);
  if (spec.type === 'spot') {
    const l = new THREE.SpotLight(color, intensity, 0, ((spec.angle ?? 40) * Math.PI) / 180, 0.4, 2);
    l.position.set(...spec.position);
    const t = spec.target ?? [spec.position[0], 0, spec.position[2]];
    l.target.position.set(...t);
    return l;
  }
  const l = new THREE.PointLight(color, intensity, 0, 2);
  l.position.set(...spec.position);
  return l;
}

// ---------------------------------------------------------------------------
// Shared object models: identical library objects (same item, size, options
// and painted slots) share one model, built once and kept across rebuilds.
// Each placed object is a light clone (shared geometry and materials); the
// model's parts are merged into one mesh per object with a material group
// per slot, so a sofa is a few draw calls instead of dozens. UVs are
// box-projected in the model's own space (texture mapping fixed to the object).

interface Template {
  /** The prepared model (null: this item reads its position, so it is built per object). */
  model: THREE.Object3D | null;
  /** The object id the model was built for (its surface keys start with it). */
  ownerId: string;
  /** Under 16" in every direction: casts no shadow (outlets, switches, small decor). */
  small: boolean;
  used: number;
}

const templates = new Map<string, Template>();
let objectBuilds = 0;
/** Object fields a shared model must not depend on. */
const PLACEMENT_FIELDS = new Set(['x', 'y', 'rotation', 'levelId']);

function disposeTemplate(t: Template): void {
  t.model?.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (mesh.isMesh) mesh.geometry.dispose();
  });
}

/** How many object models are shared, and the catalog ids built per object (diagnostics, tests). */
export function objectModelStats(): { shared: number; perObject: string[] } {
  let shared = 0;
  const perObject = new Set<string>();
  for (const [key, t] of templates) {
    if (t.model) shared += 1;
    else perObject.add(String(JSON.parse(key)[0]));
  }
  return { shared, perObject: [...perObject] };
}

/** Forget every shared object model (catalog or materials changed). */
export function clearObjectModelCache(): void {
  for (const t of templates.values()) disposeTemplate(t);
  templates.clear();
}
onMaterialsChanged(() => clearObjectModelCache());
catalog.onChange(() => clearObjectModelCache());

/** Painted slot overrides by entity id, from plan.materials ("<id>:<slot>"). */
function slotsById(materials: Record<string, string>): Map<string, [string, string][]> {
  const out = new Map<string, [string, string][]>();
  for (const [k, m] of Object.entries(materials)) {
    const i = k.indexOf(':');
    if (i <= 0) continue;
    const id = k.slice(0, i);
    let list = out.get(id);
    if (!list) out.set(id, (list = []));
    list.push([k.slice(i + 1), m]);
  }
  return out;
}

function templateKey(o: PlacedObject, slots: [string, string][] | undefined): string {
  const s = slots ? [...slots].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)) : [];
  return JSON.stringify([o.catalogId, o.width, o.depth, o.height, o.elevation, !!o.mirrored, o.props ?? null, o.label ?? null, s]);
}

/** Can these meshes be merged into one geometry (same attributes, plain meshes)? */
function attrSignature(mesh: THREE.Mesh): string | null {
  const geo = mesh.geometry as THREE.BufferGeometry;
  if (Array.isArray(mesh.material) || (mesh as THREE.InstancedMesh).isInstancedMesh || (mesh as THREE.SkinnedMesh).isSkinnedMesh) return null;
  if (Object.keys(geo.morphAttributes).length || mesh.renderOrder !== 0 || mesh.children.length) return null;
  const extra = Object.keys(mesh.userData).filter((k) => k !== 'surface' && k !== 'keepUVs');
  if (extra.length) return null;
  const parts: string[] = [];
  for (const [name, a] of Object.entries(geo.attributes)) {
    if ((a as THREE.InterleavedBufferAttribute).isInterleavedBufferAttribute) return null;
    parts.push(`${name}:${a.itemSize}:${(a as THREE.BufferAttribute).normalized ? 1 : 0}:${a.array.constructor.name}`);
  }
  return parts.sort().join(',');
}

/** Merge a model's meshes into one mesh per attribute layout, with a material group per (material, slot). */
function mergeModel(root: THREE.Object3D): THREE.Object3D {
  const meshes: [THREE.Mesh, string][] = [];
  let mergeable = true;
  root.traverse((o) => {
    if (o === root) return;
    const mesh = o as THREE.Mesh;
    if (mesh.isMesh) {
      const sig = attrSignature(mesh);
      if (sig === null) mergeable = false;
      else meshes.push([mesh, sig]);
    } else if (o.type !== 'Group' && o.type !== 'Object3D') mergeable = false;
  });
  if (!mergeable || meshes.length < 2) return root;
  // Layout -> (material, surface) -> geometries in the model's space.
  const layouts = new Map<string, Map<string, { mat: THREE.Material; surface: string | null; geos: THREE.BufferGeometry[] }>>();
  const temps: THREE.BufferGeometry[] = [];
  const disposeTemps = (keep?: Set<THREE.BufferGeometry>): void => {
    for (const g of temps) if (!keep?.has(g)) g.dispose();
  };
  for (const [mesh, sig] of meshes) {
    let buckets = layouts.get(sig);
    if (!buckets) layouts.set(sig, (buckets = new Map()));
    const mat = mesh.material as THREE.Material;
    const surface = (mesh.userData.surface as string | undefined) ?? null;
    const key = `${mat.uuid}|${surface ?? ''}`;
    let b = buckets.get(key);
    if (!b) buckets.set(key, (b = { mat, surface, geos: [] }));
    const geo = (mesh.geometry as THREE.BufferGeometry).clone();
    temps.push(geo);
    geo.applyMatrix4(mesh.matrixWorld);
    if (!geo.index) {
      const n = geo.getAttribute('position').count;
      const arr = n < 65536 ? new Uint16Array(n) : new Uint32Array(n);
      for (let i = 0; i < n; i++) arr[i] = i;
      geo.setIndex(new THREE.BufferAttribute(arr, 1));
    }
    if (mesh.matrixWorld.determinant() < 0) {
      // A mirrored part: flip its winding so it still faces out.
      const idx = geo.index!;
      for (let i = 0; i + 2 < idx.count; i += 3) {
        const t = idx.getX(i + 1);
        idx.setX(i + 1, idx.getX(i + 2));
        idx.setX(i + 2, t);
      }
    }
    geo.clearGroups();
    b.geos.push(geo);
  }
  const out = new THREE.Group();
  const kept = new Set<THREE.BufferGeometry>();
  for (const buckets of layouts.values()) {
    const geos: THREE.BufferGeometry[] = [];
    const mats: THREE.Material[] = [];
    const surfaces: (string | null)[] = [];
    for (const b of buckets.values()) {
      const one = b.geos.length === 1 ? b.geos[0] : mergeGeometries(b.geos, false);
      if (!one) {
        disposeTemps();
        return root;
      }
      if (b.geos.length > 1) temps.push(one);
      geos.push(one);
      mats.push(b.mat);
      surfaces.push(b.surface);
    }
    const merged = geos.length === 1 ? geos[0] : mergeGeometries(geos, true);
    if (!merged) {
      disposeTemps();
      return root;
    }
    if (geos.length === 1) merged.addGroup(0, merged.index ? merged.index.count : merged.getAttribute('position').count, 0);
    kept.add(merged);
    const mesh = new THREE.Mesh(merged, mats);
    mesh.userData = { keepUVs: true, surfaces };
    out.add(mesh);
  }
  disposeTemps(kept);
  for (const [mesh] of meshes) {
    if (!mesh.geometry.userData?.shared) mesh.geometry.dispose();
  }
  return out;
}

/** Build and prepare the shared model of an object, or null when its model depends on where it is. */
function buildTemplate(ctx: BuildContext, o: PlacedObject, item: CatalogItem): { template: Template | null; model: THREE.Object3D } {
  const touched = new Set<string>();
  const watched = new Proxy(o, {
    get(t, k, r) {
      if (typeof k === 'string') touched.add(k);
      return Reflect.get(t, k, r);
    },
  });
  const model = item.model(watched, makeKit(ctx, o, item));
  if (item.cacheModel === false || [...touched].some((k) => PLACEMENT_FIELDS.has(k))) return { template: null, model };
  const root = new THREE.Group();
  root.add(model);
  root.updateMatrixWorld(true);
  root.traverse((c) => {
    const mesh = c as THREE.Mesh;
    if (!mesh.isMesh) return;
    // Own copies: feature caches may share geometry between their models.
    mesh.geometry = (mesh.geometry as THREE.BufferGeometry).clone();
    if (!mesh.geometry.getAttribute('normal')) mesh.geometry.computeVertexNormals();
    if (!mesh.userData.keepUVs) applyWorldUVs(mesh);
    mesh.userData.keepUVs = true;
  });
  const prepared = mergeModel(root);
  const box = new THREE.Box3();
  prepared.updateMatrixWorld(true);
  prepared.traverse((c) => {
    const mesh = c as THREE.Mesh;
    if (!mesh.isMesh) return;
    const geo = mesh.geometry as THREE.BufferGeometry;
    geo.computeBoundingBox();
    geo.computeBoundingSphere();
    geo.userData.shared = true;
    if (geo.boundingBox) box.union(geo.boundingBox.clone().applyMatrix4(mesh.matrixWorld));
  });
  const size = box.isEmpty() ? new THREE.Vector3() : box.getSize(new THREE.Vector3());
  const template: Template = { model: prepared, ownerId: o.id, small: Math.max(size.x, size.y, size.z) < 16, used: objectBuilds };
  return { template, model: prepared.clone(true) };
}

/** A placed object's copy of a shared model, with its own painter surface keys. */
function instantiate(t: Template, o: PlacedObject): THREE.Object3D {
  const inst = t.model!.clone(true);
  if (t.ownerId === o.id) return inst;
  const from = `${t.ownerId}:`;
  const to = `${o.id}:`;
  const swap = (s: unknown): unknown => (typeof s === 'string' && s.startsWith(from) ? to + s.slice(from.length) : s);
  inst.traverse((c) => {
    const u = c.userData;
    if (u.surface) u.surface = swap(u.surface);
    if (Array.isArray(u.surfaces)) u.surfaces = u.surfaces.map(swap);
  });
  return inst;
}

registerBuilder3D({
  id: 'objects',
  order: 50,
  build(c) {
    const ctx = c as BuildContext;
    objectBuilds += 1;
    const slots = slotsById(ctx.plan.materials);
    for (const o of ctx.plan.objects) {
      const item = catalog.get(o.catalogId);
      const meta: MeshMeta = { layer: item?.layer ?? 'objects', ref: { type: 'object', id: o.id }, levelId: o.levelId };
      const g = new THREE.Group();
      g.position.set(o.x, ctx.elevation(o.levelId) + o.elevation, o.y);
      g.rotation.y = -o.rotation;
      if (o.mirrored) g.scale.x = -1;
      let model: THREE.Object3D;
      try {
        if (!item) model = placeholderModel(o, ctx);
        else {
          const key = templateKey(o, slots.get(o.id));
          let t = templates.get(key);
          if (t?.model) model = instantiate(t, o);
          else if (t) model = item.model(o, makeKit(ctx, o, item));
          else {
            const built = buildTemplate(ctx, o, item);
            t = built.template ?? { model: null, ownerId: o.id, small: false, used: objectBuilds };
            templates.set(key, t);
            model = built.model;
          }
          t.used = objectBuilds;
          if (t.small) meta.shadows = false;
        }
      } catch (err) {
        console.error(`Model for ${o.catalogId} failed`, err);
        model = placeholderModel(o, ctx);
      }
      g.add(model);
      ctx.add(g, meta);
      if (item?.lights) {
        g.updateMatrixWorld(true);
        for (const spec of item.lights(o)) {
          const l = makeLight(spec);
          l.position.applyMatrix4(g.matrixWorld);
          const t = (l as THREE.SpotLight).target;
          if (t) t.position.applyMatrix4(g.matrixWorld);
          ctx.addLight(l, { kind: 'interior', levelId: o.levelId, ref: meta.ref });
        }
      }
    }
    // Drop models no object has used for a few builds.
    for (const [key, t] of templates) {
      if (objectBuilds - t.used <= 3) continue;
      disposeTemplate(t);
      templates.delete(key);
    }
  },
});

function placeholderModel(o: PlacedObject, ctx: BuildContext): THREE.Object3D {
  const m = new THREE.Mesh(new THREE.BoxGeometry(o.width, o.height, o.depth), ctx.mat(null, 'default'));
  m.position.y = o.height / 2;
  return m;
}

// ---------------------------------------------------------------------------
// Placing objects

interface PlaceState {
  itemId: string | null;
  rotation: number;
  preview: PlacedObject | null;
  ok: boolean;
}
const place: PlaceState = { itemId: null, rotation: 0, preview: null, ok: false };
// The 3D view shows the object being placed as a ghost where it would go.
setPlacingSource({ preview: () => place.preview, ok: () => place.ok });

/** Start placing a library item (switches to the place-object tool). */
export function startPlacing(app: App, itemId: string): void {
  if (!catalog.get(itemId)) return;
  place.itemId = itemId;
  place.preview = null;
  app.select(null);
  if (app.tool === 'place-object') app.editor.setTool('place-object');
  else app.setTool('place-object');
}

/**
 * Features adjust where a library object goes while it is placed (preview
 * and click), after the wall snapping below: e.g. cabinets and appliances
 * bump against neighbouring cabinets (features/cabinets).
 */
export const placementHooks: ((app: App, item: CatalogItem, o: PlacedObject) => void)[] = [];

/** Where an item would go with the cursor at p (wall-snapping, mounting). */
export function placement(app: App, item: CatalogItem, p: Vec2, rotation: number): { o: PlacedObject; ok: boolean } {
  const level = app.level();
  const mount = item.mount ?? 'floor';
  const o: PlacedObject = {
    id: 'preview',
    levelId: level.id,
    catalogId: item.id,
    x: Math.round(p.x),
    y: Math.round(p.y),
    rotation,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: mount === 'ceiling' ? Math.max(0, level.height - item.height) : item.elevation ?? 0,
  };
  if (item.defaultProps) o.props = clone(item.defaultProps);
  let ok = true;
  if (mount !== 'ceiling' && (mount === 'wall' || item.snapToWalls !== false)) {
    let best: { center: Vec2; rot: number; d: number } | null = null;
    for (const w of app.store.wallsOn(level.id)) {
      if (wallKindOf(w).snapsObjects === false) continue;
      const c = closestOnSegment(p, w.a, w.b);
      if (c.t <= 0 || c.t >= 1) continue;
      const n = perp(norm(sub(w.b, w.a)));
      const off = dot(sub(p, c.point), n);
      const side = off >= 0 ? 1 : -1;
      const faceDist = Math.abs(off) - w.thickness / 2;
      if (faceDist > 12 + item.depth / 2) continue;
      if (!best || faceDist < best.d) {
        const front = scale(n, side);
        best = { center: add(c.point, scale(n, side * (w.thickness / 2 + item.depth / 2))), rot: Math.atan2(-front.x, front.y), d: faceDist };
      }
    }
    if (best) {
      o.x = Math.round(best.center.x * 100) / 100;
      o.y = Math.round(best.center.y * 100) / 100;
      o.rotation = normAngle(best.rot);
    } else if (mount === 'wall') ok = false;
  }
  for (const hook of placementHooks) {
    try {
      hook(app, item, o);
    } catch (err) {
      console.error('Placement hook failed', err);
    }
  }
  return { o, ok };
}

registerTool({
  id: 'place-object',
  label: 'Place Library Object',
  cursor: 'copy',
  hint: () => {
    const item = place.itemId ? catalog.get(place.itemId) : undefined;
    if (!item) return 'Pick an item in the Library panel.';
    const wall = item.mount === 'wall' ? ' It must go against a wall.' : '';
    return `Click to place ${item.name}. Near a wall it backs onto the wall.${wall} R rotates 90°. Esc ends.`;
  },
  activate(app) {
    if (!place.itemId) app.ui.showPanel('library');
  },
  deactivate() {
    place.preview = null;
  },
  pointerMove(app, e) {
    const item = place.itemId ? catalog.get(place.itemId) : undefined;
    if (!item) return;
    const r = placement(app, item, e.p, place.rotation);
    place.preview = r.o;
    place.ok = r.ok;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      app.setTool('select');
      return;
    }
    const item = place.itemId ? catalog.get(place.itemId) : undefined;
    if (!item) return;
    const r = placement(app, item, e.p, place.rotation);
    if (!r.ok) {
      app.ui.toast(`${item.name} must be placed against a wall.`);
      return;
    }
    const o: PlacedObject = { ...r.o, id: newId('obj') };
    app.store.commit((d) => d.objects.push(o));
  },
  keyDown(app, e) {
    if (e.key === 'Escape') {
      app.setTool('select');
      return true;
    }
    if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey) {
      place.rotation = normAngle(place.rotation + (e.shiftKey ? -Math.PI / 2 : Math.PI / 2));
      const item = place.itemId ? catalog.get(place.itemId) : undefined;
      if (item && place.preview) {
        const r = placement(app, item, { x: place.preview.x, y: place.preview.y }, place.rotation);
        place.preview = r.o;
        place.ok = r.ok;
      }
      return true;
    }
    return false;
  },
  overlay(_app, d) {
    const o = place.preview;
    if (!o) return;
    const item = catalog.get(o.catalogId);
    const sub2 = new DrawingBuilder('overlay');
    try {
      drawObjectSymbol(sub2, o, item);
    } catch {
      drawObjectSymbol(sub2, o, undefined);
    }
    for (const p of sub2.prims) {
      p.layer = 'overlay';
      d.add(p);
    }
    const local = frame({ x: o.x, y: o.y }, o.rotation);
    const w = o.width / 2;
    const h = o.depth / 2;
    d.polygon([local({ x: -w, y: -h }), local({ x: w, y: -h }), local({ x: w, y: h }), local({ x: -w, y: h })], {
      fill: place.ok ? 'rgba(47,125,225,0.12)' : 'rgba(194,65,45,0.15)',
      stroke: { color: place.ok ? '#2f7de1' : '#c2412d', dash: [5, 3] },
    });
  },
  idleProps(app) {
    const item = place.itemId ? catalog.get(place.itemId) : undefined;
    if (!item) return null;
    return [
      {
        title: 'Placing',
        fields: [
          { kind: 'info', label: 'Item', value: item.name },
          { kind: 'info', label: 'Size', value: `${formatLength(item.width)} × ${formatLength(item.depth)} × ${formatLength(item.height)}` },
          { kind: 'button', label: 'Rotate 90° (R)', run: () => (place.rotation = normAngle(place.rotation + Math.PI / 2)) },
          { kind: 'button', label: 'Done (Esc)', run: () => app.setTool('select') },
        ],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Library panel

function sampleObject(item: CatalogItem): PlacedObject {
  return {
    id: 'thumb',
    levelId: '',
    catalogId: item.id,
    x: 0,
    y: 0,
    rotation: 0,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: item.elevation ?? 0,
    props: item.defaultProps ? clone(item.defaultProps) : undefined,
  };
}

const thumbCache = new Map<string, string>();
catalog.onChange(() => thumbCache.clear());

/** A data-URL thumbnail of an item's plan symbol. */
export function itemThumbnail(item: CatalogItem, size = 44): string {
  const key = `${item.id}:${size}`;
  const hit = thumbCache.get(key);
  if (hit) return hit;
  const d = new DrawingBuilder('thumb');
  try {
    item.symbol(d, sampleObject(item), frame({ x: 0, y: 0 }, 0));
  } catch {
    // fall through with an empty symbol
  }
  const prims: Prim[] = d.prims.length ? d.prims : [{ k: 'poly', layer: 'thumb', pts: [{ x: -1, y: -1 }, { x: 1, y: -1 }, { x: 1, y: 1 }, { x: -1, y: 1 }], closed: true, stroke: { color: '#999' } }];
  const url = renderThumbnail(prims, size, size, { padding: 4, background: '#ffffff' }).toDataURL();
  thumbCache.set(key, url);
  return url;
}

interface CatNode {
  name: string;
  items: CatalogItem[];
  children: Map<string, CatNode>;
}

class LibraryPanel {
  root = document.createElement('div');
  private dirty = true;
  private query = '';
  private openPaths = new Set<string>(['Shapes']);
  private results = document.createElement('div');

  constructor(private app: App) {
    this.root.className = 'library';
    catalog.onChange(() => {
      this.dirty = true;
      thumbCache.clear();
    });
  }

  element(): HTMLElement {
    if (this.dirty) this.build();
    return this.root;
  }

  private build(): void {
    this.dirty = false;
    this.root.replaceChildren();
    const search = document.createElement('input');
    search.className = 'fld-input wide';
    search.placeholder = 'Search the library…';
    search.value = this.query;
    search.addEventListener('keydown', (e) => e.stopPropagation());
    search.addEventListener('input', () => {
      this.query = search.value;
      this.fill();
    });
    this.results.className = 'lib-results';
    this.root.append(search, this.results);
    this.fill();
  }

  private itemButton(item: CatalogItem): HTMLElement {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'lib-item';
    b.title = `${item.name} — ${formatLength(item.width)} × ${formatLength(item.depth)} × ${formatLength(item.height)}`;
    const img = document.createElement('img');
    img.alt = '';
    img.width = 44;
    img.height = 44;
    img.src = itemThumbnail(item);
    const label = document.createElement('span');
    label.textContent = item.name;
    b.append(img, label);
    b.addEventListener('click', () => startPlacing(this.app, item.id));
    return b;
  }

  private fill(): void {
    const box = this.results;
    box.replaceChildren();
    const q = this.query.trim().toLowerCase();
    const items = catalog.all();
    if (q) {
      const words = q.split(/\s+/);
      const hits = items
        .filter((it) => {
          const hay = `${it.name} ${it.category} ${(it.keywords ?? []).join(' ')}`.toLowerCase();
          return words.every((w) => hay.includes(w));
        })
        .sort((a, b) => a.name.localeCompare(b.name))
        .slice(0, 200);
      const grid = document.createElement('div');
      grid.className = 'lib-grid';
      for (const it of hits) grid.append(this.itemButton(it));
      box.append(hits.length ? grid : Object.assign(document.createElement('p'), { className: 'muted', textContent: 'Nothing matches.' }));
      return;
    }
    const tree: CatNode = { name: '', items: [], children: new Map() };
    for (const it of items) {
      let node = tree;
      for (const part of it.category.split('/').map((s) => s.trim()).filter(Boolean)) {
        let next = node.children.get(part);
        if (!next) node.children.set(part, (next = { name: part, items: [], children: new Map() }));
        node = next;
      }
      node.items.push(it);
    }
    const renderNode = (node: CatNode, path: string, host: HTMLElement): void => {
      for (const child of [...node.children.values()].sort((a, b) => a.name.localeCompare(b.name))) {
        const p = path ? `${path}/${child.name}` : child.name;
        const det = document.createElement('details');
        det.className = 'lib-cat';
        det.open = this.openPaths.has(p);
        const sum = document.createElement('summary');
        sum.textContent = child.name;
        det.append(sum);
        const body = document.createElement('div');
        det.append(body);
        const fillBody = (): void => {
          if (body.childElementCount) return;
          renderNode(child, p, body);
          if (child.items.length) {
            const grid = document.createElement('div');
            grid.className = 'lib-grid';
            for (const it of child.items.sort((a, b) => a.name.localeCompare(b.name))) grid.append(this.itemButton(it));
            body.append(grid);
          }
        };
        if (det.open) fillBody();
        det.addEventListener('toggle', () => {
          if (det.open) {
            this.openPaths.add(p);
            fillBody();
          } else this.openPaths.delete(p);
        });
        host.append(det);
      }
    };
    renderNode(tree, '', box);
    if (!items.length) box.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'The library is empty.' }));
  }
}

let libraryPanel: LibraryPanel | null = null;

registerSidePanel({
  id: 'library',
  label: 'Library',
  order: 10,
  render(app, el) {
    libraryPanel ??= new LibraryPanel(app);
    el.append(libraryPanel.element());
  },
});

// ---------------------------------------------------------------------------
// Generic shapes

registerCatalogItemsCore();

function registerCatalogItemsCore(): void {
  registerCatalogItem({
    id: 'shape-box',
    name: 'Box',
    category: 'Shapes',
    width: 24,
    depth: 24,
    height: 24,
    slots: { body: 'default' },
    keywords: ['block', 'cube', 'generic'],
    symbol: (d, o, local) => boxSymbol(d, o, local, { cross: true }),
    model: (o, kit) => kit.box(o.width, o.height, o.depth, 0, 0, 0, 'body'),
  });
  registerCatalogItem({
    id: 'shape-cylinder',
    name: 'Cylinder',
    category: 'Shapes',
    width: 24,
    depth: 24,
    height: 36,
    slots: { body: 'default' },
    keywords: ['column', 'round', 'generic'],
    symbol: (d, o, local) => {
      const pts: Vec2[] = [];
      for (let i = 0; i < 32; i++) {
        const a = (i / 32) * Math.PI * 2;
        pts.push(local({ x: (Math.cos(a) * o.width) / 2, y: (Math.sin(a) * o.depth) / 2 }));
      }
      d.polygon(pts, { fill: '#ffffff', stroke: { color: '#4b4840', width: 1 } });
    },
    model: (o, kit) => {
      const m = kit.cylinder(0.5, 0.5, o.height, 0, 0, 0, 'body', 32);
      m.scale.set(o.width, 1, o.depth);
      return m;
    },
  });
}
