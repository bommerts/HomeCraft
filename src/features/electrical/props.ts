// Properties and editing behaviour of electrical devices: an "Electrical"
// section (height to centre, switch type, what it controls, connections)
// and a "Light" section for every light-giving library object (on/off,
// lumens, colour temperature in Kelvin). Wall-mounted devices slide along
// walls when dragged (they can't be resized or rotated off the wall, as in
// Chief Architect), and every device shows a diamond handle to drag a wire.

import type { App } from '../../core/app';
import { frame, type DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { catalog, entityTypes, registerEntityType, registerProps, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { elecMeta, switchText } from './items';
import { KELVIN_PRESETS, LUMEN_PRESETS, kelvinToHex } from './photometry';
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
    if (item?.lights) out.push(lightSection(app, o));
    return out;
  },
});

function lightSection(app: App, o: PlacedObject): PropSection {
  const item = catalog.get(o.catalogId)!;
  let rated = 0;
  try {
    rated = item.lights!(o).reduce((s, l) => s + l.lumens, 0);
  } catch {
    rated = 800;
  }
  const lumens = Number.isFinite(Number(o.props?.lumens)) ? Number(o.props?.lumens) : rated;
  const kelvin = Number.isFinite(Number(o.props?.kelvin)) ? Number(o.props?.kelvin) : 2700;
  const kOptions = KELVIN_PRESETS.map((k) => ({ value: String(k.value), label: k.label }));
  if (!KELVIN_PRESETS.some((k) => k.value === kelvin)) kOptions.unshift({ value: String(kelvin), label: `${kelvin} K` });
  const lOptions = LUMEN_PRESETS.map((l) => ({ value: String(l.value), label: l.label }));
  if (!LUMEN_PRESETS.some((l) => l.value === lumens)) lOptions.unshift({ value: String(lumens), label: `${lumens} lm` });
  return {
    title: 'Light',
    order: 6,
    fields: [
      { kind: 'checkbox', label: 'Light on in 3D', value: o.props?.on !== false, set: (v) => setProp(app, o.id, 'on', v) },
      { kind: 'select', label: 'Output', value: String(lumens), options: lOptions, set: (v) => setProp(app, o.id, 'lumens', Number(v)) },
      { kind: 'number', label: 'Lumens', value: lumens, min: 0, max: 50000, step: 50, unit: 'lm', set: (v) => setProp(app, o.id, 'lumens', v) },
      { kind: 'select', label: 'Colour temperature', value: String(kelvin), options: kOptions, set: (v) => setProp(app, o.id, 'kelvin', Number(v)) },
      {
        kind: 'custom',
        label: 'Light colour',
        render(el) {
          const sw = document.createElement('span');
          sw.className = 'elec-swatch';
          sw.style.background = kelvinToHex(kelvin);
          sw.title = `${kelvin} K`;
          const t = document.createElement('span');
          t.className = 'elec-swatch-label';
          t.textContent = `${kelvin} K`;
          el.append(sw, t);
        },
      },
      { kind: 'info', label: 'Note', value: app.view3d.interiorLights ? 'Interior lights are on in 3D.' : 'Turn on 3D > Interior Lights to see it lit.' },
    ],
  };
}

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

/** The diamond handle that draws a wire from a selected device. */
function connectHandle(app: App, o: PlacedObject): Handle {
  const L = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const a = anchorLocal(o, wallMounted(o));
  const px = 1 / Math.max(app.editor.zoom, 0.05);
  // Wall devices: straight out into the room. Others: off a corner, clear of the resize and rotate handles.
  const p: Vec2 = wallMounted(o)
    ? L({ x: a.x, y: a.y + 6 + 16 * px })
    : L({ x: Math.min(o.width / 2, 12) + 12 * px, y: Math.min(o.depth / 2, 12) + 12 * px });
  return {
    p,
    kind: 'edge',
    cursor: 'crosshair',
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

