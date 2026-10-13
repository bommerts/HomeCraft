// The Material Painter and Material Eyedropper tools (plan and 3D view), the
// surface index built from the 3D model, plan highlighting of what a click
// will paint, and the "Surface Materials" property section (Chief's
// MATERIALS panel) for any selected entity.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import { add, labelPoint, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { hitTest } from '../../core/render2d';
import {
  catalog,
  entityTypes,
  materialDefs,
  registerPick3D,
  registerProps,
  registerTool,
  registerToolGroup,
  type Field,
  type MeshMeta,
  type PropSection,
} from '../../core/registry';
import { markNoChange } from '../../core/ui/fields';
import { faceSpans, parseSection, roomFaceKeys, shownFaceKey } from '../rooms/faces';
import { roomName } from '../rooms/index';
import { isSolidColor, paintBlended } from './blend';
import {
  applyPaint,
  currentMaterial,
  knownSurface,
  roomAlongSide,
  scopeSurfaces,
  SCOPES,
  splitKey,
  surfacesOf,
  wallFaceAt,
  wallFaceOf,
  type PaintTarget,
  type Scope,
  type SurfaceIndex,
} from './painter-core';
import { activeScope, painter, painterChanged, setActiveMaterial, setScope } from './state';

const HL = '#e8590c';
const HL_FILL = 'rgba(232, 89, 12, 0.13)';

// ---------------------------------------------------------------------------
// Names

export function materialName(id: string | null | undefined): string {
  if (id === null) return 'Default';
  if (!id) return '—';
  return materialDefs.get(id)?.name ?? id;
}

export function scopeLabel(s: Scope = painter.scope): string {
  return `${SCOPES.find((x) => x.id === s)?.label ?? s} Mode`;
}

const cap = (s: string): string => (s ? s.charAt(0).toUpperCase() + s.slice(1) : s);

// ---------------------------------------------------------------------------
// Surface index (from the built 3D model)

let indexRoot: THREE.Object3D | null = null;
let index: SurfaceIndex = new Map();

/**
 * Every paintable surface in the model with its current material and level.
 * `build` makes the model current first (it is cheap when nothing changed).
 */
export function surfaceIndex(app: App, build = true): SurfaceIndex {
  if (build) app.view3d.ensureBuilt();
  const root = app.view3d.root;
  if (root !== indexRoot) {
    indexRoot = root;
    index = new Map();
    root.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const meta = mesh.userData as MeshMeta;
      const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
      if (meta.surfaces) {
        meta.surfaces.forEach((s, i) => {
          const m = mats[i] ?? mats[0];
          if (s && m && !index.has(s)) index.set(s, { material: m.name, levelId: meta.levelId });
        });
      } else if (meta.surface && mats[0] && !index.has(meta.surface)) {
        index.set(meta.surface, { material: mats[0].name, levelId: meta.levelId });
      }
    });
    index.set('ground', { material: app.store.data.materials['ground'] ?? 'ground-grass' });
  }
  return index;
}

/** Materials in use: the model's surfaces, painted overrides and the ground, with how many surfaces show each. */
export function materialsInPlan(app: App): Map<string, number> {
  const counts = new Map<string, number>();
  const idx = surfaceIndex(app);
  for (const [, info] of idx) counts.set(info.material, (counts.get(info.material) ?? 0) + 1);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (!idx.has(k)) counts.set(m, (counts.get(m) ?? 0) + 1);
  return counts;
}

/** Surfaces (model and painted) showing a material. */
export function keysShowing(app: App, id: string): string[] {
  const idx = surfaceIndex(app);
  const keys = [...idx].filter(([, info]) => info.material === id).map(([k]) => k);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (m === id && !idx.has(k)) keys.push(k);
  return keys;
}

/** Replace a material everywhere in the plan (one undo step). Returns how many surfaces changed. */
export function replaceMaterial(app: App, from: string, to: string | null): number {
  return applyPaint(app.store, keysShowing(app, from), to);
}

/** The surfaces a click on `target` paints with the current scope. */
export function targetSurfaces(app: App, target: PaintTarget, scope: Scope = activeScope(app)): string[] {
  if (target.surface === 'ground') return ['ground'];
  return scopeSurfaces(app.store, surfaceIndex(app), target, scope, app.tool === 'paint-adjust' ? true : painter.match);
}

/** Paint a target with the active material (one undo step), blending a colour into textures when Blend Colors is on. */
export function paintTarget(app: App, target: PaintTarget): number {
  const keys = targetSurfaces(app, target);
  const blending = painter.blend && isSolidColor(painter.material);
  const n = blending ? paintBlended(app.store, surfaceIndex(app), keys, painter.material!) : applyPaint(app.store, keys, painter.material);
  if (painter.material) setActiveMaterial(app, painter.material);
  if (keys.length > 1) {
    const what = painter.material === null ? `Reset ${n} surface${n === 1 ? '' : 's'} to the default material.` : `Painted ${n} surface${n === 1 ? '' : 's'} with ${paintingName()}.`;
    app.ui.toast(n ? what : 'Those surfaces already use this material.');
  }
  refreshHover3D();
  return n;
}

let hover3d: (() => void) | null = null;

/** Update the 3D status-bar readout of the surface under the mouse (after painting it). */
export function refreshHover3D(): void {
  hover3d?.();
}

/** Load a surface's material into the painter. */
export function eyedrop(app: App, materialId: string | undefined): void {
  if (!materialId) {
    app.ui.toast('Nothing to pick up there.');
    return;
  }
  setActiveMaterial(app, materialId);
  app.ui.toast(`Picked up ${materialName(materialId)}.`);
  if (app.tool === 'paint-eyedropper') app.editor.setTool('paint');
}

// ---------------------------------------------------------------------------
// Plan targets

export interface PlanTarget extends PaintTarget {
  label: string;
}

/** Preferred slot when a library object is clicked in the plan. */
const SLOT_ORDER = ['body', 'leaf', 'frame', 'top', 'base', 'cabinet', 'box', 'door', 'seat', 'fabric', 'shade'];

function pickSlot(keys: string[]): string {
  for (const s of SLOT_ORDER) {
    const k = keys.find((x) => splitKey(x).slot === s);
    if (k) return k;
  }
  return keys[0];
}

/** What a plan click at p would paint: an object's main slot, a wall face, or a room's floor/ceiling. */
export function planTarget(app: App, p: Vec2): PlanTarget | null {
  const store = app.store;
  const levelId = app.levelId;
  const zoom = app.editor.zoom;
  const idx = surfaceIndex(app);
  const hit = hitTest(app.editor.prims, p, 4 / zoom, zoom);
  const ref = hit?.ref;
  if (ref && ref.type !== 'wall' && ref.type !== 'room') {
    const keys = surfacesOf(idx, ref.id);
    if (keys.length) {
      const surface = pickSlot(keys);
      return { surface, levelId, at: p, label: `${entityTitle(app, ref)} ${splitKey(surface).slot}` };
    }
  }
  const walls = store.wallsOn(levelId).filter((w) => idx.has(`${w.id}:left`) || idx.has(`${w.id}:right`));
  const face = wallFaceAt(walls, p, 10 / zoom);
  if (face) {
    const room = store.roomAt(levelId, face.at);
    // The part of the side under the click: the section of the room it looks into when that is painted.
    const surface = shownFaceKey(store.data, face.wall.id, face.side, roomAlongSide(store, face.wall, face.side, face.at));
    return { surface, levelId, at: face.at, label: room ? `Wall (${roomName(room)})` : 'Wall (exterior)' };
  }
  const room = store.roomAt(levelId, p);
  if (room) {
    let slot: string = painter.roomSlot;
    if (!idx.has(`${room.id}:${slot}`)) slot = 'floor';
    if (!idx.has(`${room.id}:${slot}`)) return null;
    return { surface: `${room.id}:${slot}`, levelId, at: p, label: `${roomName(room)} ${slot}` };
  }
  return null;
}

function entityTitle(app: App, ref: EntityRef): string {
  try {
    return entityTypes.get(ref.type)?.title(app, ref.id) ?? cap(ref.type);
  } catch {
    return cap(ref.type);
  }
}

/** Highlight surfaces in the plan (wall faces, room floors/ceilings, objects). */
function drawSurfaces(app: App, d: DrawingBuilder, keys: string[]): void {
  const levelId = app.levelId;
  const outlines = app.store.outlines(levelId);
  const others = new Set<string>();
  for (const key of keys) {
    const { entity, slot } = splitKey(key);
    const face = wallFaceOf(app.store, key);
    if (face?.section) {
      // A room's section of a side: where the side looks into that room.
      const w = face.wall;
      if (w.levelId !== levelId) continue;
      const u = norm(sub(w.b, w.a));
      const off = scale(perp(u), (face.side === 'left' ? 1 : -1) * (w.thickness / 2));
      for (const sp of faceSpans(app.store, w, face.side)) {
        if ((sp.room?.id ?? null) === face.section.roomId) d.line(add(add(w.a, scale(u, sp.f0)), off), add(add(w.a, scale(u, sp.f1)), off), { color: HL, width: 4 });
      }
      continue;
    }
    const w = app.store.wall(entity);
    if (w && (slot === 'left' || slot === 'right')) {
      const o = w.levelId === levelId ? outlines.get(w.id) : undefined;
      if (o) d.line(slot === 'left' ? o.aLeft : o.aRight, slot === 'left' ? o.bLeft : o.bRight, { color: HL, width: 4 });
      continue;
    }
    if (slot === 'floor' || slot === 'ceiling') {
      const r = app.store.room(entity);
      if (r && r.levelId === levelId) d.polygon(r.inner, { fill: HL_FILL, stroke: { color: HL, width: 1.5, dash: slot === 'ceiling' ? [6, 4] : undefined } });
      continue;
    }
    others.add(entity);
  }
  if (!others.size) return;
  for (const prim of app.editor.prims) {
    if (prim.k !== 'poly' || !prim.ref || !others.has(prim.ref.id)) continue;
    d.poly(prim.pts, { closed: prim.closed, fill: prim.closed ? HL_FILL : undefined, stroke: { color: HL, width: 2 } });
  }
}

// ---------------------------------------------------------------------------
// Tools

const svgCursor = (svg: string, x: number, y: number, fallback: string): string =>
  `url("data:image/svg+xml,${encodeURIComponent(svg)}") ${x} ${y}, ${fallback}`;

export const PAINT_ICON =
  '<svg viewBox="0 0 16 16"><rect x="1.5" y="1.5" width="10" height="4.2" rx="1" fill="currentColor"/><path d="M11.5 3.6h2v4.2H7.8v2.4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><rect x="6.6" y="10" width="2.4" height="5" rx="0.7" fill="currentColor"/></svg>';
export const DROPPER_ICON =
  '<svg viewBox="0 0 16 16"><path d="M10.4 1.9a1.9 1.9 0 0 1 2.7 0l1 1a1.9 1.9 0 0 1 0 2.7l-1.6 1.6.8.8-1 1-4.4-4.4 1-1 .8.8z" fill="currentColor"/><path d="M7.6 5.8 2.7 10.7 2 14l3.3-.7 4.9-4.9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>';

const PAINT_CURSOR = svgCursor(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g stroke="#fff" stroke-width="2.4" stroke-linejoin="round"><rect x="3" y="2" width="14" height="6" rx="1.2" fill="#fff"/><path d="M17 5h3v6h-8v3" fill="none"/><rect x="10.3" y="14" width="3.4" height="8" rx="1" fill="#fff"/></g><rect x="3" y="2" width="14" height="6" rx="1.2" fill="#e8590c" stroke="#2a2925" stroke-width="1"/><path d="M17 5h3v6h-8v3" fill="none" stroke="#2a2925" stroke-width="1.4"/><rect x="10.3" y="14" width="3.4" height="8" rx="1" fill="#2a2925"/></svg>',
  12,
  23,
  'crosshair',
);
const DROPPER_CURSOR = svgCursor(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M15.5 2.8a2.8 2.8 0 0 1 4 0l1.5 1.5a2.8 2.8 0 0 1 0 4l-2.4 2.4 1.2 1.2-1.5 1.5-6.6-6.6 1.5-1.5 1.2 1.2z" fill="#2a2925" stroke="#fff" stroke-width="1.2"/><path d="M11.4 8.7 4 16.1 3 21l4.9-1 7.4-7.4" fill="#fff" stroke="#2a2925" stroke-width="1.6" stroke-linejoin="round"/></svg>',
  3,
  21,
  'crosshair',
);

export const ADJUST_ICON =
  '<svg viewBox="0 0 16 16"><rect x="1.5" y="1.5" width="9.5" height="9.5" rx="1" fill="currentColor" opacity=".55"/><path d="M1.5 5.2h9.5M1.5 8.4h9.5M5 1.5v3.7M8 5.2v3.2" stroke="currentColor" stroke-width=".9" fill="none"/><circle cx="11.6" cy="11.6" r="2.3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M11.6 7.9v1.4M11.6 13.9v1.4M7.9 11.6h1.4M13.9 11.6h1.4" stroke="currentColor" stroke-width="1.4"/></svg>';

export const ADJUST_CURSOR = svgCursor(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="M2 2l6.5 15 2.2-6.3L17 8.5z" fill="#fff" stroke="#2a2925" stroke-width="1.2" stroke-linejoin="round"/><circle cx="17" cy="17" r="3.4" fill="#e8590c" stroke="#2a2925" stroke-width="1.2"/><path d="M17 11.6v2M17 20.4v2M11.6 17h2M20.4 17h2" stroke="#2a2925" stroke-width="1.6"/></svg>',
  2,
  2,
  'default',
);

registerToolGroup({ id: 'materials', label: 'Materials', order: 70 });

let hover: { target: PlanTarget; keys: string[]; eyedrop: boolean } | null = null;

/** The painter's material for the status bar ("Default" when it removes painted materials). */
export function paintingName(): string {
  const name = painter.material === null ? 'Use Default Material' : materialName(painter.material);
  return painter.blend && isSolidColor(painter.material) ? `${name} (blended)` : name;
}

function painterHint(): string {
  return `Material Painter: ${paintingName()} · ${scopeLabel()}. Click a room, wall face or object here or in the 3D view; Alt+click picks up a material. Esc stops.`;
}

export function painterSections(app: App): PropSection[] {
  const fields: Field[] = [
    { kind: 'material', label: 'Material', value: painter.material, set: (v) => setActiveMaterial(app, v) },
    {
      kind: 'select',
      label: 'Scope',
      value: painter.scope,
      options: SCOPES.map((s) => ({ value: s.id, label: s.label })),
      set: (v) => setScope(app, v as Scope),
    },
    {
      kind: 'checkbox',
      label: 'Only Replace the Clicked Material (Object and Room modes)',
      value: painter.match,
      set: (v) => {
        painter.match = v;
        painterChanged(app);
      },
    },
    {
      kind: 'select',
      label: 'Room clicks paint',
      value: painter.roomSlot,
      options: [
        { value: 'floor', label: 'Floor' },
        { value: 'ceiling', label: 'Ceiling' },
      ],
      set: (v) => {
        painter.roomSlot = v === 'ceiling' ? 'ceiling' : 'floor';
        painterChanged(app);
      },
    },
    { kind: 'button', label: 'Open the Materials library', run: () => app.ui.showPanel('materials') },
  ];
  return [{ title: 'Material Painter', fields }];
}

registerTool({
  id: 'paint',
  label: 'Material Painter',
  group: 'materials',
  menu: '3D/Materials',
  key: 'p',
  order: 10,
  icon: PAINT_ICON,
  cursor: PAINT_CURSOR,
  hint: () => painterHint(),
  activate(app) {
    hover = null;
    app.ui.showPanel('materials');
  },
  deactivate() {
    hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const t = planTarget(app, e.p);
    if (e.alt) {
      eyedrop(app, t ? currentMaterial(surfaceIndex(app), app.store.data, t.surface) : undefined);
      return;
    }
    if (!t) {
      app.ui.toast('Click a room, a wall face or an object to paint it.');
      return;
    }
    paintTarget(app, t);
    hover = null;
  },
  pointerMove(app, e) {
    const t = planTarget(app, e.p);
    hover = t ? { target: t, keys: e.alt ? [t.surface] : targetSurfaces(app, t), eyedrop: e.alt } : null;
  },
  overlay(app, d) {
    if (!hover) return;
    drawSurfaces(app, d, hover.keys);
    const cur = currentMaterial(surfaceIndex(app, false), app.store.data, hover.target.surface);
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const text = hover.eyedrop
      ? `${hover.target.label}: ${materialName(cur)}  (pick up)`
      : `${hover.target.label}: ${materialName(cur)} → ${materialName(painter.material)}${hover.keys.length > 1 ? `  (${hover.keys.length} surfaces)` : ''}`;
    d.text({ x: app.editor.mouse.x + 16 * px, y: app.editor.mouse.y + 18 * px }, text, { px: 11, align: 'left', baseline: 'top', color: '#2a2925', bg: 'rgba(255,255,255,0.94)' });
  },
  idleProps: (app) => painterSections(app),
});

registerTool({
  id: 'paint-eyedropper',
  label: 'Material Eyedropper',
  group: 'materials',
  menu: '3D/Materials',
  order: 11,
  icon: DROPPER_ICON,
  cursor: DROPPER_CURSOR,
  hint: () => 'Material Eyedropper: click a surface in the plan or the 3D view to load its material into the painter.',
  activate() {
    hover = null;
  },
  deactivate() {
    hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const t = planTarget(app, e.p);
    eyedrop(app, t ? currentMaterial(surfaceIndex(app), app.store.data, t.surface) : undefined);
  },
  pointerMove(app, e) {
    const t = planTarget(app, e.p);
    hover = t ? { target: t, keys: [t.surface], eyedrop: true } : null;
  },
  overlay(app, d) {
    if (!hover) return;
    drawSurfaces(app, d, hover.keys);
    const cur = currentMaterial(surfaceIndex(app, false), app.store.data, hover.target.surface);
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    d.text({ x: app.editor.mouse.x + 16 * px, y: app.editor.mouse.y + 18 * px }, `${hover.target.label}: ${materialName(cur)}`, {
      px: 11,
      align: 'left',
      baseline: 'top',
      color: '#2a2925',
      bg: 'rgba(255,255,255,0.94)',
    });
  },
  idleProps: (app) => painterSections(app),
});

// ---------------------------------------------------------------------------
// 3D

/** Tools that read surfaces in the 3D view (painter, eyedropper, Adjust Material Definition). */
const isPainting = (app: App): boolean => app.tool === 'paint' || app.tool === 'paint-eyedropper' || app.tool === 'paint-adjust';

export interface HitInfo {
  surface: string | null;
  shown: string | undefined;
  levelId: string;
  at: Vec2;
}

export function hitInfo(app: App, hit: THREE.Intersection): HitInfo {
  const mesh = hit.object as THREE.Mesh;
  const meta = mesh.userData as MeshMeta;
  const mi = hit.face?.materialIndex ?? 0;
  const surface = meta.surfaces?.[mi] ?? meta.surface ?? null;
  const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  const shown = (mats[mi] ?? mats[0])?.name;
  const levelId = meta.levelId ?? (surface ? app.store.levelIdOf(splitKey(surface).entity) : undefined) ?? app.levelId;
  // A plan point just in front of the clicked face (inside the room it faces).
  let at: Vec2 = { x: hit.point.x, y: hit.point.z };
  if (hit.face) {
    const n = hit.face.normal.clone().transformDirection(mesh.matrixWorld);
    const h = Math.hypot(n.x, n.z);
    if (h > 0.3) at = { x: at.x + (n.x / h) * 3, y: at.y + (n.z / h) * 3 };
  }
  return { surface, shown, levelId, at };
}

registerPick3D({
  id: 'materials.painter',
  pick(app, hit, e) {
    if (app.tool !== 'paint' && app.tool !== 'paint-eyedropper') return false;
    const info = hitInfo(app, hit);
    if (e.altKey || app.tool === 'paint-eyedropper') {
      eyedrop(app, info.surface ? currentMaterial(surfaceIndex(app), app.store.data, info.surface) ?? info.shown : info.shown);
      return true;
    }
    if (!info.surface) {
      app.ui.toast("That surface can't be painted.");
      return true;
    }
    paintTarget(app, { surface: info.surface, levelId: info.levelId, at: info.at });
    return true;
  },
});

/**
 * 3D extras while a painter tool is active: the painter cursor, a status-bar
 * readout of the surface under the mouse, and painting the ground (which is
 * not part of the picked model).
 */
export function initPainter3D(app: App): void {
  const el = app.view3d.renderer.domElement;
  const updateCursor = (): void => {
    el.style.cursor = app.tool === 'paint' ? PAINT_CURSOR : app.tool === 'paint-eyedropper' ? DROPPER_CURSOR : app.tool === 'paint-adjust' ? ADJUST_CURSOR : '';
  };
  app.editor.onToolChange(() => {
    updateCursor();
    lastMove = null;
  });
  updateCursor();

  const ray = new THREE.Raycaster();
  const ndc = new THREE.Vector2();
  const visible = (o: THREE.Object3D): boolean => {
    for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
    return true;
  };
  const cast = (e: { clientX: number; clientY: number }): THREE.Intersection | null => {
    const r = el.getBoundingClientRect();
    ndc.set(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(ndc, app.view3d.camera);
    return ray.intersectObject(app.view3d.root, true).find((h) => (h.object as THREE.Mesh).isMesh && visible(h.object)) ?? null;
  };

  // Status bar: the material being painted and the target's current material [M p.1103].
  let last = 0;
  let lastMove: { clientX: number; clientY: number } | null = null;
  const readout = (e: { clientX: number; clientY: number }, fresh: boolean): void => {
    const hit = cast(e);
    const idle =
      app.tool === 'paint'
        ? painterHint()
        : app.tool === 'paint-adjust'
          ? `Adjust Material Definition (${scopeLabel(painter.adjustScope)}): click a surface to edit its material.`
          : 'Material Eyedropper: click a surface to pick up its material.';
    if (!hit) {
      app.ui.setHint(idle);
      return;
    }
    const info = hitInfo(app, hit);
    // After painting, the model is rebuilt first so the readout shows the new material.
    const cur = info.surface ? currentMaterial(surfaceIndex(app, fresh), app.store.data, info.surface) ?? info.shown : info.shown;
    app.ui.setHint(
      app.tool === 'paint'
        ? `Surface: ${materialName(cur)}${info.surface ? '' : ' (not paintable)'}   ·   Painting: ${paintingName()} (${scopeLabel()})   ·   Alt+click picks up`
        : app.tool === 'paint-adjust'
          ? `Surface: ${materialName(cur)}   ·   Adjust Material Definition (${scopeLabel(painter.adjustScope)}): click to edit this material`
          : `Surface: ${materialName(cur)}   ·   click to pick it up`,
    );
  };
  el.addEventListener('pointermove', (e) => {
    if (!isPainting(app) || e.buttons !== 0 || app.view3d.mode !== 'orbit') return;
    lastMove = { clientX: e.clientX, clientY: e.clientY };
    const now = performance.now();
    if (now - last < 90) return;
    last = now;
    readout(e, false);
  });
  el.addEventListener('pointerleave', () => (lastMove = null));
  // Undo, redo and dialogs change surfaces under a still mouse too.
  let pending = false;
  app.store.onChange(() => {
    if (pending || !lastMove || !isPainting(app)) return;
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      hover3d?.();
    });
  });
  hover3d = () => {
    if (!lastMove || !isPainting(app) || app.view3d.mode !== 'orbit') return;
    try {
      readout(lastMove, true);
    } catch (err) {
      console.error(err);
    }
  };

  let down: { x: number; y: number } | null = null;
  el.addEventListener('pointerdown', (e) => (down = e.button === 0 ? { x: e.clientX, y: e.clientY } : null));
  el.addEventListener('pointerup', (e) => {
    const d = down;
    down = null;
    if (!d || e.button !== 0 || !isPainting(app) || app.view3d.mode !== 'orbit') return;
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4) return;
    if (cast(e)) return; // the model was hit: the pick handler deals with it
    const ground = app.view3d.ground;
    if (!ground.visible) return;
    if (!ray.intersectObject(ground, false).length) return;
    if (e.altKey || app.tool === 'paint-eyedropper') eyedrop(app, app.store.data.materials['ground'] ?? 'ground-grass');
    else paintTarget(app, { surface: 'ground', levelId: app.levelId });
  });
}

// ---------------------------------------------------------------------------
// Surface Materials (properties panel)

interface Slot {
  key: string;
  label: string;
  /** Several surfaces edited together (a room's walls): "No Change" while they differ. */
  keys?: string[];
}

const ROOM_SLOT_LABELS: Record<string, string> = { 'base-molding': 'Baseboard', 'chair-rail': 'Chair Rail', 'crown-molding': 'Crown Molding' };

/** The paintable surfaces of an entity, with friendly labels. */
export function entitySlots(app: App, ref: EntityRef): Slot[] {
  const store = app.store;
  if (ref.type === 'room') {
    const room = store.room(ref.id);
    if (!room) return [];
    const idx = surfaceIndex(app, false);
    const out: Slot[] = [
      { key: `${ref.id}:floor`, label: 'Floor' },
      { key: `${ref.id}:ceiling`, label: 'Ceiling' },
    ];
    // Chief: a room's wall material can be changed in the Room Specification dialog [M p.393]; a wall shared with other rooms only where it faces this one.
    const sides = roomFaceKeys(store, room).filter((k) => knownSurface(idx, store.data, k));
    if (sides.length) out.push({ key: sides[0], keys: sides, label: 'Walls' });
    const own = surfacesOf(idx, ref.id)
      .map((k) => splitKey(k).slot)
      .filter((s) => s !== 'floor' && s !== 'ceiling');
    const order = ['base-molding', 'chair-rail', 'crown-molding'];
    own.sort((a, b) => (order.indexOf(a) < 0 ? 99 : order.indexOf(a)) - (order.indexOf(b) < 0 ? 99 : order.indexOf(b)) || a.localeCompare(b));
    for (const s of own) out.push({ key: `${ref.id}:${s}`, label: ROOM_SLOT_LABELS[s] ?? cap(s.replace(/-/g, ' ')) });
    return out;
  }
  if (ref.type === 'wall') {
    const w = store.wall(ref.id);
    if (!w || (w.kind && w.kind !== 'wall' && !surfaceIndex(app, false).has(`${w.id}:left`))) return [];
    // Each side names the rooms it looks into (several where walls tee into it); its rooms' sections go with it.
    const side = (s: 'left' | 'right'): Slot => {
      const names = [...new Set(faceSpans(store, w, s).map((sp) => (sp.room ? roomName(sp.room) : 'Exterior')))];
      const key = `${w.id}:${s}`;
      const sections = Object.keys(store.data.materials).filter((k) => parseSection(k)?.wallId === w.id && parseSection(k)?.side === s);
      return { key, keys: [key, ...sections], label: `${names.join(', ') || 'Exterior'} side` };
    };
    return [side('left'), side('right')];
  }
  if (ref.type === 'object') {
    const o = store.object(ref.id);
    const item = o ? catalog.get(o.catalogId) : undefined;
    const slots = Object.keys(item?.slots ?? {});
    if (slots.length) return slots.map((s) => ({ key: `${ref.id}:${s}`, label: cap(s) }));
  }
  if (ref.type === 'opening') {
    const op = store.opening(ref.id);
    const known = surfacesOf(surfaceIndex(app, false), ref.id);
    const slots = known.length ? known.map((k) => splitKey(k).slot) : op?.kind === 'door' ? ['leaf', 'trim', 'hardware'] : op?.kind === 'window' ? ['frame', 'glass', 'trim'] : ['trim'];
    return slots.map((s) => ({ key: `${ref.id}:${s}`, label: cap(s) }));
  }
  return surfacesOf(surfaceIndex(app, false), ref.id).map((k) => ({ key: k, label: cap(splitKey(k).slot) }));
}

registerProps({
  id: 'materials.surfaces',
  type: '*',
  order: 90,
  sections(app, ref) {
    const slots = entitySlots(app, ref);
    if (!slots.length) return null;
    const plan = app.store.data;
    const room = ref.type === 'room' ? app.store.room(ref.id) : undefined;
    const inside = room ? labelPoint(room.inner) : null;
    const fields: Field[] = slots.map((s) => {
      const keys = s.keys ?? [s.key];
      const values = new Set(keys.map((k) => plan.materials[k] ?? null));
      const f: Field = {
        kind: 'material',
        label: s.label,
        value: values.size === 1 ? [...values][0] : null,
        set: (v: string | null) => {
          applyPaint(app.store, keys, v);
          // Painting an untagged room tags it: keep the (renamed) room selected.
          if (room && inside && ref.id.startsWith('auto:')) {
            const now = app.store.roomAt(room.levelId, inside);
            if (now) app.select({ type: 'room', id: now.id });
          }
        },
      };
      return values.size > 1 ? markNoChange(f) : f;
    });
    return { title: 'Surface Materials', order: 90, fields };
  },
});
