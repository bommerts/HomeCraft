// The 'run' entity (a pipe or duct polyline): select, move, rotate, copy,
// vertex and segment handles, temporary segment dimensions, and its
// properties panel.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { clone, copyMaterialOverrides, newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, type Field, type Handle } from '../../core/registry';
import { formatLength } from '../../core/units';
import { specFields, type RunSpec } from './fields';
import { findTees, isDuct, kindInfo, length3D, planLength, runElbows, runPath3D, runWidth, type MepRun } from './model';
import { baseHeightOf, ensureRuns, findRun, heightAboveFloor, runById, runsOn, snapMep } from './store';

const DIM = '#2f7de1';

function rot(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
}

/** Line a dragged vertex up with its neighbours (orthogonal legs) when it is close to doing so. */
function alignToNeighbours(q: Vec2, neighbours: Vec2[], tol: number): Vec2 {
  const out = { ...q };
  for (const n of neighbours) {
    if (Math.abs(out.x - n.x) < tol) out.x = n.x;
    if (Math.abs(out.y - n.y) < tol) out.y = n.y;
  }
  return out;
}

registerEntityType({
  id: 'run',
  title: (app, id) => {
    const r = runById(app, id);
    return r ? kindInfo(r.kind).title : 'Pipe';
  },
  exists: (app, id) => !!runById(app, id),
  levelOf: (app, id) => runById(app, id)?.levelId,
  remove(d, id) {
    d.mepRuns = (d.mepRuns ?? []).filter((r) => r.id !== id);
  },
  // Moving a run on purpose lets go of the fixtures its ends were drawn to.
  translate(d, id, delta) {
    const r = findRun(d, id);
    if (!r) return;
    r.pts = r.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
    delete r.startAt;
    delete r.endAt;
  },
  rotate(d, id, angle, about) {
    const r = findRun(d, id);
    if (!r) return;
    r.pts = r.pts.map((p) => rot(p, about, angle));
    delete r.startAt;
    delete r.endAt;
  },
  copy: (app, id) => {
    const r = runById(app, id);
    return r ? clone(r) : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as MepRun;
    if (!src || !Array.isArray(src.pts) || src.pts.length < 2) return null;
    const run: MepRun = { ...clone(src), id: newId('run'), levelId, pts: src.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y })) };
    delete run.auto;
    delete run.startAt;
    delete run.endAt;
    ensureRuns(d).push(run);
    copyMaterialOverrides(d, src.id, run.id);
    return run.id;
  },
  handles(app, id): Handle[] {
    const r = runById(app, id);
    if (!r) return [];
    const hs: Handle[] = [];
    r.pts.forEach((p, i) => {
      hs.push({
        p: { ...p },
        kind: 'corner',
        cursor: 'crosshair',
        drag: (a) => ({
          move(_q, e) {
            const run = findRun(a.store.data, id);
            if (!run || !run.pts[i]) return;
            const neighbours = [run.pts[i - 1], run.pts[i + 1]].filter(Boolean) as Vec2[];
            const s = snapMep(a, e, { from: null, angles: 'free', exceptRunId: id, system: kindInfo(run.kind).system });
            const q = s.kind === 'grid' && !e.ctrl ? alignToNeighbours(s.point, neighbours, 8 / Math.max(a.editor.zoom, 0.01)) : s.point;
            run.pts[i] = q;
            // An end dropped on a fixture connection follows that fixture; anywhere else lets go.
            const end = i === 0 ? 'startAt' : i === run.pts.length - 1 ? 'endAt' : null;
            if (end) {
              if (s.attach) run[end] = s.attach;
              else delete run[end];
            }
          },
        }),
      });
    });
    // Segment handles move one leg sideways, keeping its neighbours' directions.
    for (let i = 0; i + 1 < r.pts.length; i++) {
      const a0 = r.pts[i];
      const b0 = r.pts[i + 1];
      const L = Math.hypot(b0.x - a0.x, b0.y - a0.y);
      if (L < 12 / Math.max(app.editor.zoom, 0.01) * 3) continue;
      const n = { x: -(b0.y - a0.y) / L, y: (b0.x - a0.x) / L };
      hs.push({
        p: { x: (a0.x + b0.x) / 2, y: (a0.y + b0.y) / 2 },
        kind: 'edge',
        cursor: 'move',
        drag: (a, start) => {
          const pa = { ...a0 };
          const pb = { ...b0 };
          const grid = Number(a.prefs.get('grid')) || 1;
          return {
            move(q) {
              const run = findRun(a.store.data, id);
              if (!run || !run.pts[i + 1]) return;
              const k = Math.round(((q.x - start.x) * n.x + (q.y - start.y) * n.y) / grid) * grid;
              run.pts[i] = { x: pa.x + n.x * k, y: pa.y + n.y * k };
              run.pts[i + 1] = { x: pb.x + n.x * k, y: pb.y + n.y * k };
            },
          };
        },
      });
    }
    return hs;
  },
  open: (app) => app.ui.showPanel('properties'),
  overlay(app, id, d) {
    const r = runById(app, id);
    if (!r) return;
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const off = (isDuct(r) ? runWidth(r) / 2 : 0) + 20 * px;
    for (let i = 0; i + 1 < r.pts.length; i++) {
      const a = r.pts[i];
      const b = r.pts[i + 1];
      const L = Math.hypot(b.x - a.x, b.y - a.y);
      if (L * app.editor.zoom < 36) continue;
      const n = { x: -(b.y - a.y) / L, y: (b.x - a.x) / L };
      const sa = { x: a.x + n.x * off, y: a.y + n.y * off };
      const sb = { x: b.x + n.x * off, y: b.y + n.y * off };
      d.line(sa, sb, { color: DIM, width: 1 });
      for (const s of [sa, sb]) d.line({ x: s.x - n.x * 4 * px, y: s.y - n.y * 4 * px }, { x: s.x + n.x * 4 * px, y: s.y + n.y * 4 * px }, { color: DIM });
      d.text({ x: (sa.x + sb.x) / 2, y: (sa.y + sb.y) / 2 }, formatLength(L), { px: 11, bold: true, color: DIM, bg: 'rgba(255,255,255,0.92)' });
    }
  },
});

// ---------------------------------------------------------------------------
// Properties

/** Default riser target for a run: up to a stub-out from below, down to a register from the ceiling. */
export function defaultRise(app: App, run: MepRun): number {
  const h = heightAboveFloor(app, run);
  const levelH = app.store.level(run.levelId)?.height ?? 96;
  if (run.elevation === 'ceiling') return isDuct(run) ? levelH : Math.round(levelH - 12);
  if (run.elevation === 'joists') return isDuct(run) ? 0 : 18;
  return Math.round(h + 24);
}

function centerline(h: number): string {
  if (Math.abs(h) < 0.05) return 'At floor level';
  return h > 0 ? `${formatLength(h)} above floor` : `${formatLength(-h)} below floor`;
}

registerProps({
  id: 'run',
  type: 'run',
  order: 0,
  sections(app, ref) {
    const r = runById(app, ref.id);
    if (!r) return null;
    const edit = (fn: (x: MepRun, d: PlanData) => void): void =>
      app.store.commit((d) => {
        const x = findRun(d, r.id);
        if (x) fn(x, d);
      });
    const apply = (patch: Partial<RunSpec>): void =>
      edit((x) => {
        for (const [k, v] of Object.entries(patch)) {
          if (v === undefined) delete (x as unknown as Record<string, unknown>)[k];
          else (x as unknown as Record<string, unknown>)[k] = v;
        }
      });
    const info = kindInfo(r.kind);
    const fields: Field[] = specFields(r, apply, { resetSizeOnKind: false });
    const riser = (end: 'riseStart' | 'riseEnd', label: string): void => {
      const has = typeof r[end] === 'number';
      fields.push({
        kind: 'checkbox',
        label,
        value: has,
        set: (v) =>
          edit((x) => {
            if (v) x[end] = defaultRise(app, x);
            else delete x[end];
          }),
      });
      if (has) fields.push({ kind: 'length', label: end === 'riseStart' ? 'Start riser height' : 'End riser height', value: r[end]!, min: -480, set: (v) => edit((x) => (x[end] = v)) });
    };
    riser('riseStart', 'Riser at start');
    riser('riseEnd', 'Riser at end');
    fields.push({ kind: 'text', label: 'Label', value: r.label ?? '', set: (v) => edit((x) => (v.trim() ? (x.label = v.trim()) : delete x.label)) });

    const path = runPath3D(r, baseHeightOf(app, r), app.store.elevation(r.levelId));
    const tees = findTees(runsOn(app, r.levelId)).filter((t) => t.hostId === r.id).length;
    const elbows = runElbows(r);
    fields.push(
      { kind: 'info', label: 'Length', value: formatLength(length3D(path)) },
      { kind: 'info', label: 'Plan length', value: formatLength(planLength(r.pts)) },
      { kind: 'info', label: 'Centerline', value: centerline(heightAboveFloor(app, r)) },
      { kind: 'info', label: 'Fittings', value: `${elbows} elbow${elbows === 1 ? '' : 's'}${tees ? `, ${tees} tee${tees === 1 ? '' : 's'}` : ''}` },
    );
    if (r.auto)
      fields.push({
        kind: 'info',
        label: 'Origin',
        value: `${info.family === 'duct' ? 'Connect Registers' : 'Connect Fixtures'} (routed again when it runs again or a connected fixture or wall moves)`,
      });
    fields.push(
      {
        kind: 'button',
        label: r.kind === 'drain' ? 'Reverse flow direction' : 'Reverse direction',
        run: () =>
          edit((x) => {
            x.pts.reverse();
            const s = x.riseStart;
            const e = x.riseEnd;
            if (e === undefined) delete x.riseStart;
            else x.riseStart = e;
            if (s === undefined) delete x.riseEnd;
            else x.riseEnd = s;
            const a = x.startAt;
            const b = x.endAt;
            if (b === undefined) delete x.startAt;
            else x.startAt = b;
            if (a === undefined) delete x.endAt;
            else x.endAt = a;
          }),
      },
      { kind: 'button', label: `Delete ${info.family === 'duct' ? 'duct' : 'pipe'}`, danger: true, run: () => app.editor.deleteSelection() },
    );
    return { title: info.title, order: 0, fields };
  },
});
