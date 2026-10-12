// Molding Polylines and Molding Lines (Build > Trim): the tools (click and
// drag a rectangle / a line, or click two points), the plan symbol, the
// entity (move, rotate, copy, corner handles), the Molding Polyline
// Specification dialog sections, the 3D sweep, and Make Room Molding
// Polyline for a selected room [M p.463, p.978–986].

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, scale, type Vec2 } from '../../core/geometry';
import { clone, ensureRoomTag, newId, type PlanData, type Room } from '../../core/model';
import { registerDrawer, registerEntityType, registerProps, registerTool, roomKind, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { trimIcon } from './icons';
import { formatLength } from '../../core/units';
import { moldingListField } from './editor';
import { itemOutline, roomMoldingList, roomMoldings, type MoldingTotal, addToTotals } from './plan';
import { polylineLength, polylineNormals, polylineRuns, polylineItemY, rectanglePath, type MoldingPolyline } from './polyline-geom';
import { profileById } from './profiles';
import { moldingDefaults, TYPE_LABEL, validList, type MoldingItem } from './settings';
import { sweepRuns } from './sweep';
import { roomFloorOffset } from '../rooms/structure';
import { roomRuns } from './runs';

const STROKE = '#6b4f2e';
const FILL = 'rgba(176, 138, 88, 0.28)';
const PREVIEW = '#0a64ff';

const list = (d: PlanData): MoldingPolyline[] => (Array.isArray(d.moldingPolylines) ? d.moldingPolylines : []);
const find = (d: PlanData, id: string): MoldingPolyline | undefined => list(d).find((p) => p.id === id);

/** The profile new molding polylines use: the last one picked this session, else a square board. */
let lastProfile = 'board-1x4';
export function rememberProfile(id: string): void {
  if (profileById(id)) lastProfile = id;
}

function defaultItems(): MoldingItem[] {
  const p = profileById(lastProfile) ?? profileById('board-1x4')!;
  return [{ profile: p.id, type: p.kind === 'crown' ? 'crown' : p.kind === 'chair' ? 'chair' : 'base', height: p.size, vOffset: 0 }];
}

// ---------------------------------------------------------------------------
// Plan

function maxDepth(items: MoldingItem[]): number {
  let m = 0;
  for (const it of items) for (const q of itemOutline(it)) m = Math.max(m, q.x);
  return m;
}

export function drawMoldingPolyline(d: DrawingBuilder, pl: Pick<MoldingPolyline, 'pts' | 'closed' | 'flip' | 'items' | 'skip'>, stroke = STROKE, dash?: number[]): void {
  if (pl.pts.length < 2) return;
  const depth = Math.max(0.5, maxDepth(validList(pl.items)));
  // The band the profiles occupy, on their side of the path.
  for (const run of polylineRuns({ pts: pl.pts, closed: pl.closed, flip: pl.flip, skip: pl.skip })) {
    const segs = run.closed ? run.pts.length : run.pts.length - 1;
    for (let i = 0; i < segs; i++) {
      const a = run.pts[i];
      const b = run.pts[(i + 1) % run.pts.length];
      const n = run.normals[i];
      d.polygon([a, b, add(b, scale(n, depth)), add(a, scale(n, depth))], { fill: FILL });
    }
  }
  d.poly(pl.closed ? [...pl.pts, pl.pts[0]] : pl.pts, { stroke: { color: stroke, width: 1.4, dash } });
}

registerDrawer({
  id: 'molding-polylines',
  order: 58,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const pl of list(app.store.data)) {
      if (pl.levelId !== level.id) continue;
      d.with({ layer: 'moldings', ref: { type: 'molding-polyline', id: pl.id }, pick: 2 }, () => drawMoldingPolyline(d, pl));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

/** Sweep a level's molding polylines (called by the moldings builder). */
export function buildMoldingPolylines(
  ctx: { plan: PlanData; mat(key: string | null, id: string): THREE.Material; add(o: THREE.Object3D, meta: object): void },
  levelId: string,
  elevation: number,
  defaultMaterial: string,
): void {
  for (const pl of list(ctx.plan)) {
    if (pl.levelId !== levelId) continue;
    const runs = polylineRuns(pl);
    if (!runs.length) continue;
    validList(pl.items).forEach((item, i) => {
      const geo = sweepRuns(runs, itemOutline(item), elevation + polylineItemY(pl, item));
      if (!geo) return;
      const surface = `${pl.id}:molding${i ? `-${i}` : ''}`;
      const mesh = new THREE.Mesh(geo, ctx.mat(surface, pl.material ?? defaultMaterial));
      mesh.userData.moldingIndex = i;
      ctx.add(mesh, { layer: 'moldings', ref: { type: 'molding-polyline', id: pl.id }, levelId, surface });
    });
  }
}

/** Lengths of the plan's molding polylines for the molding report and estimate. */
export function polylineTotals(d: PlanData, map: Map<string, MoldingTotal>): void {
  for (const pl of list(d)) {
    const L = polylineLength(pl);
    addToTotals(
      map,
      validList(pl.items)
        .map((item) => ({ item, type: item.type, profile: profileById(item.profile)!, length: L }))
        .filter((m) => !!m.profile),
    );
  }
}

// ---------------------------------------------------------------------------
// Entity

function rotatePoint(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: about.x + x * c - y * s, y: about.y + x * s + y * c };
}

registerEntityType({
  id: 'molding-polyline',
  title: (app, id) => {
    const pl = find(app.store.data, id);
    return pl && !pl.closed && pl.pts.length === 2 ? 'Molding Line' : 'Molding Polyline';
  },
  exists: (app, id) => !!find(app.store.data, id),
  levelOf: (app, id) => find(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.moldingPolylines) d.moldingPolylines = d.moldingPolylines.filter((p) => p.id !== id);
  },
  translate(d, id, delta) {
    const pl = find(d, id);
    if (pl) pl.pts = pl.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
  },
  rotate(d, id, angle, about) {
    const pl = find(d, id);
    if (pl) pl.pts = pl.pts.map((p) => rotatePoint(p, about, angle));
  },
  reflect(d, id, a, b) {
    const pl = find(d, id);
    if (!pl) return;
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const L2 = dx * dx + dy * dy || 1;
    pl.pts = pl.pts.map((p) => {
      const t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / L2;
      const f = { x: a.x + dx * t, y: a.y + dy * t };
      return { x: 2 * f.x - p.x, y: 2 * f.y - p.y };
    });
    if (!pl.closed) pl.flip = !pl.flip || undefined;
  },
  copy: (app, id) => {
    const pl = find(app.store.data, id);
    return pl ? clone(pl) : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as MoldingPolyline;
    if (!src || !Array.isArray(src.pts)) return null;
    const pl: MoldingPolyline = { ...clone(src), id: newId('mp'), levelId, pts: src.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y })) };
    (d.moldingPolylines ??= []).push(pl);
    return pl.id;
  },
  handles(app, id) {
    const pl = find(app.store.data, id);
    if (!pl) return [];
    return pl.pts.map(
      (p, i): Handle => ({
        p,
        kind: 'corner',
        cursor: 'move',
        drag: (a: App, start: Vec2): DragSession => {
          const from = { ...p };
          return {
            move(q, e) {
              const snapped = e.snap({ free: e.shift }).point;
              const target = snapped ?? q;
              const cur = find(a.store.data, id);
              if (!cur || !cur.pts[i]) return;
              cur.pts[i] = dist(target, start) < 1e-9 ? from : { x: target.x, y: target.y };
            },
          };
        },
      }),
    );
  },
});

// ---------------------------------------------------------------------------
// Specification

function editPolyline(app: App, id: string, fn: (pl: MoldingPolyline) => void): void {
  app.store.commit((d) => {
    const pl = find(d, id);
    if (pl) fn(pl);
  });
}

registerProps({
  id: 'molding-polyline',
  type: 'molding-polyline',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const pl = find(app.store.data, ref.id);
    if (!pl) return null;
    const defaults = moldingDefaults(app.store.data.settings);
    const general: Field[] = [
      { kind: 'length', label: 'Height', value: pl.height, min: -240, max: 600, set: (v) => editPolyline(app, ref.id, (x) => (x.height = v)) },
      pl.closed
        ? { kind: 'checkbox', label: 'Extrude inside polyline', value: !pl.flip, set: (v) => editPolyline(app, ref.id, (x) => (x.flip = v ? undefined : true)) }
        : { kind: 'checkbox', label: 'Profile on the right of the line (as drawn)', value: !pl.flip, set: (v) => editPolyline(app, ref.id, (x) => (x.flip = v ? undefined : true)) },
      { kind: 'info', label: 'Edges', value: String(pl.closed ? pl.pts.length : pl.pts.length - 1) },
      { kind: 'info', label: 'Length', value: formatLength(Math.round(polylineLength(pl))) },
    ];
    if (pl.skip?.length) general.push({ kind: 'button', label: 'Molding on every edge', run: () => editPolyline(app, ref.id, (x) => delete x.skip) });
    return [
      { title: 'Molding Polyline', order: 0, fields: general },
      {
        title: 'Moldings',
        order: 30,
        panel: 'Moldings',
        fields: [
          moldingListField(app, {
            key: `mp:${ref.id}`,
            own: () => find(app.store.data, ref.id)?.items ?? [],
            fallback: () => [],
            set: (items) =>
              editPolyline(app, ref.id, (x) => {
                x.items = items ?? [];
                const last = items?.[items.length - 1];
                if (last) rememberProfile(last.profile);
              }),
            defaults,
            startOffset: () => 0,
            offsetLabel: (t) => (t === 'crown' ? 'Vertical offset (down from height)' : 'Vertical offset (up from height)'),
          }),
        ],
      },
      {
        title: 'Materials',
        order: 90,
        fields: [{ kind: 'material', label: 'Molding', value: pl.material ?? null, set: (v) => editPolyline(app, ref.id, (x) => (x.material = v ?? undefined)) }],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Tools

interface DrawState {
  start: Vec2 | null;
  cur: Vec2 | null;
  dragged: boolean;
}

function drawTool(o: { id: string; label: string; rect: boolean; description: string; icon: string }): void {
  const st: DrawState = { start: null, cur: null, dragged: false };
  const reset = (): void => {
    st.start = null;
    st.cur = null;
    st.dragged = false;
  };
  const pathOf = (a: Vec2, b: Vec2): Vec2[] => (o.rect ? rectanglePath(a, b) : [a, b]);
  const finish = (app: App, a: Vec2, b: Vec2): void => {
    reset();
    if (o.rect ? Math.abs(a.x - b.x) < 1 || Math.abs(a.y - b.y) < 1 : dist(a, b) < 1) return;
    const pl: MoldingPolyline = { id: newId('mp'), levelId: app.levelId, pts: pathOf(a, b), closed: o.rect, height: 0, items: defaultItems() };
    app.store.commit((d) => {
      (d.moldingPolylines ??= []).push(pl);
    });
    app.editor.requestDraw();
  };
  registerTool({
    id: o.id,
    label: o.label,
    menu: 'Build/Trim',
    order: o.rect ? 2 : 1,
    icon: o.icon,
    description: o.description,
    hint: () =>
      st.start
        ? o.rect
          ? 'Click (or release) at the opposite corner of the molding polyline. Esc cancels.'
          : 'Click (or release) at the end of the molding line. Esc cancels.'
        : o.rect
          ? 'Click and drag a rectangle for a closed molding polyline (profiles inside).'
          : 'Click and drag a molding line (profiles on its right as drawn).',
    deactivate() {
      reset();
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const p = e.snap({ free: e.shift }).point;
      if (!st.start) {
        st.start = p;
        st.cur = p;
        st.dragged = false;
        return;
      }
      finish(app, st.start, p);
    },
    pointerMove(app, e) {
      if (!st.start) return;
      st.cur = e.snap({ free: e.shift, from: o.rect ? null : st.start }).point;
      if (dist(st.cur, st.start) * app.editor.zoom > 6) st.dragged = true;
      app.editor.requestDraw();
    },
    pointerUp(app, e) {
      if (!st.start || !st.dragged) return;
      finish(app, st.start, e.snap({ free: e.shift, from: o.rect ? null : st.start }).point);
    },
    keyDown(app, e) {
      if (e.key === 'Escape' && st.start) {
        reset();
        app.editor.requestDraw();
        return true;
      }
      return false;
    },
    overlay(_app, d) {
      if (!st.start || !st.cur) return;
      const pts = pathOf(st.start, st.cur);
      drawMoldingPolyline(d, { pts, closed: o.rect, items: defaultItems() }, PREVIEW, [5, 3]);
    },
  });
}

drawTool({
  id: 'moldings.line',
  label: 'Molding Line',
  rect: false,
  description: 'Draw a straight molding (a profile swept along a line).',
  icon: trimIcon('moldings.line'),
});
drawTool({
  id: 'moldings.polyline',
  label: 'Molding Polyline',
  rect: true,
  description: 'Draw a closed rectangular molding polyline; edit its corners, height and profiles afterwards.',
  icon: trimIcon('moldings.polyline'),
});

// ---------------------------------------------------------------------------
// Make Room Molding Polyline

async function makeRoomPolyline(app: App, room: Room): Promise<void> {
  const placed = roomMoldings(app.store, room);
  const listNow = roomMoldingList(app.store, room);
  const floor = roomFloorOffset(room.tag);
  const options = placed.map((m, i) => ({ value: String(i), label: `${TYPE_LABEL[m.type]}: ${m.profile.label}` }));
  options.push({ value: 'blank', label: 'Blank Molding' });
  let choice = options[0].value;
  let height = placed[0] ? placed[0].y - floor : 0;
  const r = await app.ui.dialog({
    title: 'Make Room Molding Polyline',
    width: '420px',
    sections: [
      {
        title: 'Convert Molding',
        fields: [
          {
            kind: 'select',
            label: 'Convert molding',
            value: choice,
            options,
            set: (v) => {
              choice = v;
              const m = placed[Number(v)];
              if (m) height = m.y - floor;
            },
          },
          { kind: 'length', label: 'Height (from room floor)', value: height, min: -24, max: 600, set: (v) => (height = v) },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok') return;
  const m = choice === 'blank' ? null : placed[Number(choice)];
  const runs = m ? m.runs : roomRuns(app.store, room, floor + height, floor + height + 1);
  if (!runs.length) {
    app.ui.toast('This room has no walls to follow.', 'error');
    return;
  }
  const item: MoldingItem[] = m ? [{ ...m.item, vOffset: 0, hOffset: m.item.hOffset }] : [];
  const created: string[] = [];
  app.store.commit((d) => {
    for (const run of runs) {
      const pl: MoldingPolyline = { id: newId('mp'), levelId: room.levelId, pts: run.pts.map((p) => ({ ...p })), closed: run.closed, height: floor + height, items: clone(item) };
      // Keep the profiles on the room side.
      const n = polylineNormals(pl)[0];
      if (n && run.normals[0] && n.x * run.normals[0].x + n.y * run.normals[0].y < 0) pl.flip = true;
      (d.moldingPolylines ??= []).push(pl);
      created.push(pl.id);
    }
    // Chief: the converted molding is removed from the room itself (the same undo step).
    if (m) {
      const tag = ensureRoomTag(d, room);
      tag.moldingList = listNow.filter((_, i) => i !== m.index);
      delete tag.moldings;
    }
  });
  app.select(created.map((id) => ({ type: 'molding-polyline', id })));
  app.ui.toast(`${created.length} molding polyline${created.length === 1 ? '' : 's'} made from the room.`, 'success');
}

registerEditTool({
  id: 'moldings.makeRoomPolyline',
  label: 'Make Room Molding Polyline',
  order: 245,
  types: ['room'],
  multi: false,
  description: 'Convert one of the room’s moldings to molding polylines that can be edited on their own.',
  appliesTo: (app, refs) => {
    const room = refs.length === 1 ? app.store.room(refs[0].id) : undefined;
    return !!room && roomKind(room) !== 'exterior';
  },
  run: (app, refs) => {
    const room = app.store.room(refs[0].id);
    if (room) return makeRoomPolyline(app, room);
  },
});
