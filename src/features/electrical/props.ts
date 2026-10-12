// Properties and editing behaviour of electrical devices: an "Electrical"
// section (height to centre, the wall it hangs on, switch type, what it
// controls, connections). Light fixtures' light sources are on the LIGHT
// DATA panel (lightdata.ts). Wall-mounted devices slide along walls when
// dragged (they can't be resized or rotated off the wall, as in Chief
// Architect), and switches, outlets and lights show Chief's diamond-shaped
// Electrical Connection handle below their symbol [M p.699].

import type { App } from '../../core/app';
import { frame, type DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { toolCursor } from '../../core/plan-handles';
import { catalog, entityTypes, registerEntityType, registerProps, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { elecMeta, switchText } from './items';
import { anchorLocal } from './symbols';
import { wallMount } from './tools';
import {
  connectable,
  connectDrag,
  deviceAt,
  deviceRole,
  drawCircuit,
  loadsOf,
  startWiringFrom,
  switchesOf,
  waysOf,
  wallMounted,
  wiresAt,
  wiresOf,
} from './wiring';
import { newId } from '../../core/model';

function editObject(app: App, id: string, fn: (o: PlacedObject) => void): void {
  app.store.commit((d) => {
    const o = d.objects.find((x) => x.id === id);
    if (o) fn(o);
  });
}

function setProp(app: App, id: string, key: string, value: unknown): void {
  editObject(app, id, (o) => {
    o.props = { ...(o.props ?? {}), [key]: value };
  });
}

/** "3 lights, 1 outlet" */
function describeLoads(app: App, ids: Iterable<string>): string {
  const counts = new Map<string, number>();
  for (const id of ids) {
    const o = app.store.object(id);
    if (!o) continue;
    const m = elecMeta(o.catalogId);
    const kind = m?.kind === 'outlet' ? 'outlet' : m?.kind === 'fan' ? 'fan' : 'light';
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  const parts = [...counts].map(([k, n]) => `${n} ${k}${n === 1 ? '' : 's'}`);
  return parts.length ? parts.join(', ') : 'nothing yet';
}

registerProps({
  id: 'electrical-device',
  type: 'object',
  order: 5,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    if (!o) return null;
    const meta = elecMeta(o.catalogId);
    const item = catalog.get(o.catalogId);
    const out: PropSection[] = [];
    if (meta || item?.lights) {
      const fields: Field[] = [];
      if (meta) fields.push({ kind: 'info', label: 'Device', value: meta.description });
      if (wallMounted(o)) {
        fields.push({
          kind: 'length',
          label: 'Height to centre',
          value: o.elevation + o.height / 2,
          min: 0,
          set: (v) => editObject(app, o.id, (x) => (x.elevation = Math.max(0, v - x.height / 2))),
        });
        if (meta) {
          const w = o.elecWall && app.store.wall(o.elecWall.wall);
          fields.push({
            kind: 'info',
            label: 'Mounted on',
            value: w ? 'A wall: it moves with the wall and is deleted with it' : 'No wall (move it onto a wall face to attach it)',
          });
        }
      }
      const role = deviceRole(o);
      if (meta?.kind === 'switch') {
        const ways = waysOf(app, o.id);
        const auto = o.props?.autoType !== false;
        const label = switchText(o);
        const name = label.startsWith('S3') ? '3-way' : label.startsWith('S4') ? '4-way' : 'single-pole';
        fields.push(
          { kind: 'info', label: 'Switch type', value: `${label} — ${name}${auto && ways > 1 ? ' (from wiring)' : ''}` },
          { kind: 'checkbox', label: 'Change type automatically when wired', value: auto, set: (v) => setProp(app, o.id, 'autoType', v) },
          { kind: 'info', label: 'Controls', value: describeLoads(app, loadsOf(app, o.id)) },
        );
      } else if (role === 'load') {
        const sw = switchesOf(app, o.id);
        fields.push({ kind: 'info', label: 'Switched by', value: sw.length ? `${sw.length} switch${sw.length === 1 ? '' : 'es'}` : 'not switched' });
      }
      if (connectable(o)) {
        const n = wiresAt(app.store.data, o.id).length;
        fields.push(
          { kind: 'info', label: 'Connections', value: String(n) },
          { kind: 'button', label: 'Wire to other devices…', run: () => startWiringFrom(app, o.id) },
        );
        if (n) {
          fields.push({
            kind: 'button',
            label: 'Remove its connections',
            danger: true,
            run: () =>
              app.store.commit((d) => {
                if (d.wires) d.wires = d.wires.filter((w) => w.from !== o.id && w.to !== o.id);
              }),
          });
        }
      }
      if (fields.length) out.push({ title: 'Electrical', order: 5, fields });
    }
    return out;
  },
});

// ---------------------------------------------------------------------------
// Editing behaviour (wraps the core 'object' entity type, in init)

const isElectrical = (o: PlacedObject | undefined): o is PlacedObject => !!o && !!elecMeta(o.catalogId);

/** Drag a wall-mounted device along walls (hopping to the nearest wall face). */
function wallDrag(app: App, id: string): DragSession {
  return {
    move(p) {
      const o = app.store.data.objects.find((x) => x.id === id);
      if (!o) return;
      const m = wallMount(app, o.levelId, p, 36);
      if (!m) return;
      o.x = Math.round((m.face.x + (m.n.x * o.depth) / 2) * 1000) / 1000;
      o.y = Math.round((m.face.y + (m.n.y * o.depth) / 2) * 1000) / 1000;
      o.rotation = Math.atan2(-m.n.x, m.n.y);
    },
  };
}

/** Pointer over the Electrical Connection handle: the tool's icon (Chief swaps the arrow for it). */
const CONNECT_CURSOR = toolCursor(
  '<svg viewBox="0 0 16 16"><circle cx="3" cy="12" r="2" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="13" cy="5" r="2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4.6 10.8Q6 3.5 11.2 4.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-dasharray="2 1.4"/></svg>',
);

/** Chief's diamond-shaped Electrical Connection handle, below the object's symbol (on screen). */
function connectHandle(app: App, o: PlacedObject): Handle {
  const L = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const px = 1 / Math.max(app.editor.zoom, 0.05);
  let p: Vec2;
  if (wallMounted(o)) {
    // Wall devices: just past the symbol, into the room.
    const a = anchorLocal(o, true);
    p = L({ x: a.x, y: a.y + 5 + 14 * px });
  } else {
    // Ceiling and floor objects: below the symbol on screen (plan +y), clear of its rays.
    const r = Math.max(o.width, o.depth) / 2;
    p = { x: o.x, y: o.y + r + 4 + 14 * px };
  }
  return {
    p,
    kind: 'edge',
    shape: 'diamond',
    cursor: CONNECT_CURSOR,
    drag(app2, start) {
      connectDrag.active = true;
      connectDrag.from = o.id;
      connectDrag.to = start;
      connectDrag.target = null;
      return {
        move(q) {
          connectDrag.to = q;
          const t = deviceAt(app2, q);
          connectDrag.target = t && t !== o.id ? t : null;
        },
        end() {
          const t = connectDrag.target;
          connectDrag.active = false;
          connectDrag.target = null;
          if (!t) return;
          const d = app2.store.data;
          const other = d.objects.find((x) => x.id === t);
          if (!other || other.levelId !== o.levelId) return;
          if (wiresOf(d).some((w) => (w.from === o.id && w.to === t) || (w.from === t && w.to === o.id))) return;
          // The new connection takes the Electrical Connection Defaults' curvature (no bow of its own).
          d.wires ??= [];
          d.wires.push({ id: newId('wire'), levelId: o.levelId, from: o.id, to: t });
        },
      };
    },
  };
}

export function wrapObjectEntity(): void {
  const base = entityTypes.get('object');
  if (!base) return;
  registerEntityType({
    ...base,
    handles(app, id) {
      const own = base.handles?.(app, id) ?? [];
      const o = app.store.object(id);
      if (!o || !connectable(o)) return own;
      const big = Math.max(o.width, o.depth) >= 20;
      const hs = isElectrical(o) ? (wallMounted(o) ? [] : big ? own : own.filter((h) => h.kind === 'rotate')) : own;
      return [...hs, connectHandle(app, o)];
    },
    overlay(app, id, d: DrawingBuilder) {
      const o = app.store.object(id);
      if (!isElectrical(o)) {
        base.overlay?.(app, id, d);
        return;
      }
      if (!wallMounted(o) && Math.max(o.width, o.depth) >= 20) base.overlay?.(app, id, d);
      if (wallMounted(o)) {
        const L = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
        const a = anchorLocal(o, true);
        const px = 1 / Math.max(app.editor.zoom, 0.05);
        d.text(L({ x: a.x, y: a.y - 8 * px - 4 }), `${formatLength(o.elevation + o.height / 2)} AFF`, {
          px: 10,
          bold: true,
          color: '#2f7de1',
          bg: 'rgba(255,255,255,0.92)',
        });
      }
      drawCircuit(app, id, d);
    },
    drag(app, id, start) {
      const o = app.store.object(id);
      if (isElectrical(o) && wallMounted(o)) return wallDrag(app, id);
      return base.drag?.(app, id, start) ?? null;
    },
  });
}

