// Room labels in the 3D view (layer room-labels-3d, hidden by default):
// a camera-facing card with the room's name and size floating in each
// named room. Textures are cached by text so rebuilds stay cheap.

import * as THREE from 'three';
import { labelPoint } from '../../core/geometry';
import type { App } from '../../core/app';
import { registerBuilder3D } from '../../core/registry';

const PX_PER_IN = 5.5;
const NAME_PX = 60;
const SUB_PX = 38;
const FONT = 'system-ui, "Segoe UI", sans-serif';

interface CachedLabel {
  material: THREE.MeshBasicMaterial;
  width: number;
  height: number;
}

const cache = new Map<string, CachedLabel>();

function roundRect(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number): void {
  g.beginPath();
  g.moveTo(x + r, y);
  g.arcTo(x + w, y, x + w, y + h, r);
  g.arcTo(x + w, y + h, x, y + h, r);
  g.arcTo(x, y + h, x, y, r);
  g.arcTo(x, y, x + w, y, r);
  g.closePath();
}

function labelCard(name: string, lines: string[], used: Set<string>): CachedLabel | null {
  const key = [name, ...lines].join('\n');
  used.add(key);
  const hit = cache.get(key);
  if (hit) return hit;
  const canvas = document.createElement('canvas');
  const g = canvas.getContext('2d');
  if (!g) return null;
  g.font = `600 ${NAME_PX}px ${FONT}`;
  let w = g.measureText(name).width;
  g.font = `${SUB_PX}px ${FONT}`;
  for (const l of lines) w = Math.max(w, g.measureText(l).width);
  const pad = 22;
  const W = Math.ceil(w + pad * 2);
  const H = Math.ceil(pad * 1.6 + NAME_PX * 1.1 + lines.length * SUB_PX * 1.25);
  canvas.width = W;
  canvas.height = H;
  g.fillStyle = 'rgba(255, 255, 255, 0.86)';
  g.strokeStyle = 'rgba(60, 56, 48, 0.35)';
  g.lineWidth = 2;
  roundRect(g, 1, 1, W - 2, H - 2, 14);
  g.fill();
  g.stroke();
  g.textAlign = 'center';
  g.textBaseline = 'top';
  g.fillStyle = '#2b2924';
  g.font = `600 ${NAME_PX}px ${FONT}`;
  let y = pad * 0.8;
  g.fillText(name, W / 2, y);
  y += NAME_PX * 1.1;
  g.fillStyle = '#5b5446';
  g.font = `${SUB_PX}px ${FONT}`;
  for (const l of lines) {
    g.fillText(l, W / 2, y);
    y += SUB_PX * 1.25;
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  const material = new THREE.MeshBasicMaterial({ map: tex, transparent: true, depthWrite: false, toneMapped: false, side: THREE.DoubleSide });
  const card = { material, width: W / PX_PER_IN, height: H / PX_PER_IN };
  cache.set(key, card);
  return card;
}

export interface Label3D {
  roomId: string;
  levelId: string;
  name: string;
  lines: string[];
  /** Plan position of the label (default: the room's centre). */
  at?: { x: number; y: number };
  /** Height of the room's floor above its level's (sunken and raised rooms). */
  floor?: number;
}

/** Register the 3D label builder; `labels` lists what to show (computed by the caller each build). */
export function registerLabels3D(labels: (app: App, levelId: string) => Label3D[]): void {
  registerBuilder3D({
    id: 'room-labels-3d',
    order: 90,
    build(ctx) {
      if (typeof document === 'undefined') return;
      const used = new Set<string>();
      for (const level of ctx.plan.levels) {
        const rooms = new Map(ctx.store.rooms(level.id).map((r) => [r.id, r]));
        for (const l of labels(ctx.app, level.id)) {
          const room = rooms.get(l.roomId);
          if (!room) continue;
          const card = labelCard(l.name, l.lines, used);
          if (!card) continue;
          // (The view disposes geometries on rebuild, so each mesh gets its own.)
          const mesh = new THREE.Mesh(new THREE.PlaneGeometry(card.width, card.height), card.material);
          const p = l.at ?? labelPoint(room.inner);
          mesh.position.set(p.x, level.elevation + (l.floor ?? 0) + 60, p.y);
          mesh.renderOrder = 20;
          // Billboard: face the camera every frame. Seen from outside, the
          // current floor's labels draw over its walls so every name reads;
          // walking (and on other floors) they sit in the scene.
          const app = ctx.app;
          const levelId = level.id;
          mesh.onBeforeRender = (_r, _s, camera) => {
            mesh.quaternion.copy(camera.quaternion);
            mesh.updateMatrixWorld();
            card.material.depthTest = app.view3d?.mode === 'walk' || app.levelId !== levelId;
          };
          ctx.add(mesh, { layer: 'room-labels-3d', ref: { type: 'room', id: room.id }, levelId: level.id, shadows: false, keepUVs: true });
        }
      }
      // Evict only unused label textures/materials after the pass so live meshes are never disposed mid-build.
      if (cache.size > 400 && ctx.shared?.get('fullScene') === true) {
        for (const [key, c] of cache) {
          if (used.has(key)) continue;
          c.material.map?.dispose();
          c.material.dispose();
          cache.delete(key);
        }
      }
    },
  });
}
