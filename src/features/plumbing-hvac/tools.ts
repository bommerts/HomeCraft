// The Pipe and Duct tools: click points to draw a run. Legs snap orthogonal
// (Shift: 45°/90° only; Ctrl: any angle); clicking a pipe end, a fixture connection or another
// run adds the elbow needed to get there squarely. Each click is one undo
// step; double-click, right-click or Esc finishes. Typing a length and Enter
// places the next point at that distance. Starting on the free end of a run
// of the same size continues that run.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import type { PropSection, Tool, ToolPointer } from '../../core/registry';
import { formatLength, isMetric, parseLength } from '../../core/units';
import { drawRun } from './draw2d';
import { kindChange, specFields, type RunSpec } from './fields';
import { ductShape, kindInfo, makeRun, orthoLegs, type MepRun, type RunKind } from './model';
import { ensureRuns, findRun, heightAboveFloor, runById, runsOn, snapMep, type MepSnap } from './store';

const PREVIEW = '#2f7de1';

/** Settings for new runs drawn with a tool (kept for the session). */
export const pipeSettings: RunSpec = { kind: 'cold', size: 0.75, elevation: 'joists' };
export const ductSettings: RunSpec = { kind: 'supply-duct', size: 6, shape: 'round', ductWidth: 14, ductHeight: 8, elevation: 'ceiling' };

function applyPatch(spec: RunSpec, patch: Partial<RunSpec>): void {
  for (const [k, v] of Object.entries(patch)) {
    if (v === undefined) delete (spec as Record<string, unknown>)[k];
    else (spec as Record<string, unknown>)[k] = v;
  }
}

/** The new run's fields from tool settings. */
function specOf(s: RunSpec): Partial<MepRun> {
  const out: Partial<MepRun> = { size: s.size, elevation: s.elevation };
  if (s.elevation === 'custom') out.z = s.z ?? 48;
  if (s.material) out.material = s.material;
  if (s.kind === 'drain') out.slope = s.slope ?? 0.25;
  if (kindInfo(s.kind).family === 'duct' && ductShape(s) === 'rect') {
    out.shape = 'rect';
    out.ductWidth = s.ductWidth ?? 14;
    out.ductHeight = s.ductHeight ?? 8;
  }
  return out;
}

function sameSpec(r: MepRun, s: RunSpec): boolean {
  if (r.kind !== s.kind || r.elevation !== s.elevation) return false;
  if (kindInfo(r.kind).family === 'duct' && ductShape(r) === 'rect') return ductShape(s) === 'rect' && r.ductWidth === s.ductWidth && r.ductHeight === s.ductHeight;
  return ductShape(r) === ductShape(s) && Math.abs(r.size - s.size) < 1e-6;
}

interface ToolOpts {
  id: string;
  label: string;
  family: 'pipe' | 'duct';
  settings: RunSpec;
  menu: string;
  order: number;
  icon: string;
}

function runTool(opts: ToolOpts): Tool {
  const st = {
    runId: null as string | null,
    /** Extending the run at its first point (prepending). */
    atStart: false,
    start: null as Vec2 | null,
    cursor: null as MepSnap | null,
    typed: '',
  };
  let subscribed = false;
  const word = opts.family === 'duct' ? 'duct' : 'pipe';

  const reset = (app: App): void => {
    st.runId = null;
    st.atStart = false;
    st.start = null;
    st.typed = '';
    app.editor.setLengthEntry(null);
  };
  const current = (app: App): MepRun | undefined => (st.runId ? runById(app, st.runId) : undefined);
  const last = (app: App): Vec2 | null => {
    if (st.runId) {
      const r = current(app);
      if (!r) return null;
      return st.atStart ? r.pts[0] : r.pts[r.pts.length - 1];
    }
    return st.start;
  };
  const prevDir = (app: App): Vec2 | null => {
    const r = current(app);
    if (!r || r.pts.length < 2) return null;
    const [a, b] = st.atStart ? [r.pts[1], r.pts[0]] : [r.pts[r.pts.length - 2], r.pts[r.pts.length - 1]];
    return { x: b.x - a.x, y: b.y - a.y };
  };
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);

  /** The points a click at `s` adds after `from`. */
  const legsTo = (app: App, from: Vec2, s: MepSnap, free: boolean): Vec2[] => {
    if (free || s.kind === 'ortho' || s.kind === 'align') return [s.point];
    return orthoLegs(from, s.point, prevDir(app));
  };

  /** A same-size run whose free end (no riser) is at p, to continue drawing from. */
  const joinable = (app: App, p: Vec2): { id: string; atStart: boolean } | null => {
    for (const r of runsOn(app, app.levelId)) {
      if (!sameSpec(r, opts.settings)) continue;
      const a = r.pts[0];
      const b = r.pts[r.pts.length - 1];
      if (Math.hypot(b.x - p.x, b.y - p.y) < 0.5 && r.riseEnd === undefined) return { id: r.id, atStart: false };
      if (Math.hypot(a.x - p.x, a.y - p.y) < 0.5 && r.riseStart === undefined) return { id: r.id, atStart: true };
    }
    return null;
  };

  const addPoints = (app: App, pts: Vec2[]): void => {
    const from = last(app);
    if (!from) return;
    const clean = pts.filter((p, i) => Math.hypot(p.x - (i ? pts[i - 1] : from).x, p.y - (i ? pts[i - 1] : from).y) > 0.25);
    if (!clean.length) return;
    app.store.commit((d) => {
      if (st.runId) {
        const r = findRun(d, st.runId);
        if (!r) return;
        if (st.atStart) r.pts.unshift(...[...clean].reverse());
        else r.pts.push(...clean);
        return;
      }
      const run = makeRun(newId('run'), app.levelId, opts.settings.kind, [from, ...clean], specOf(opts.settings));
      ensureRuns(d).push(run);
      st.runId = run.id;
      st.atStart = false;
    });
    st.typed = '';
    showTyped(app);
  };

  const click = (app: App, s: MepSnap, free: boolean): void => {
    const from = last(app);
    if (!from) {
      const join = joinable(app, s.point);
      if (join) {
        st.runId = join.id;
        st.atStart = join.atStart;
      } else st.start = { ...s.point };
      return;
    }
    if (Math.hypot(s.point.x - from.x, s.point.y - from.y) < 0.5) return;
    addPoints(app, legsTo(app, from, s, free));
  };

  const snapAt = (app: App, e: ToolPointer): MepSnap => snapMep(app, e, { from: last(app), ortho: !e.shift, system: kindInfo(opts.settings.kind).system });

  return {
    id: opts.id,
    label: opts.label,
    group: 'plumbing',
    menu: opts.menu,
    order: opts.order,
    icon: opts.icon,
    cursor: 'crosshair',
    hint: (app) =>
      last(app)
        ? `Click the next point (or type a length and press Enter). Legs stay square; Shift: 45°/90° only; Ctrl: any angle. Double-click, right-click or Esc finishes the ${word}.`
        : `Click to start a ${kindInfo(opts.settings.kind).label.toLowerCase()} ${word}. Start on the end of a matching ${word} to continue it. Set the system and size in Properties.`,
    activate(app) {
      app.ui.showPanel('properties');
      if (subscribed) return;
      subscribed = true;
      // Undo can remove the run being drawn: stop drawing it rather than continue from nowhere.
      app.store.onChange(() => {
        if (app.tool !== opts.id || !st.runId) return;
        if (!runById(app, st.runId)) reset(app);
      });
    },
    deactivate: (app) => reset(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        reset(app);
        return;
      }
      const s = snapAt(app, e);
      st.cursor = s;
      click(app, s, e.shift);
    },
    pointerMove(app, e) {
      st.cursor = snapAt(app, e);
    },
    doubleClick: (app) => reset(app),
    keyDown(app, e) {
      const from = last(app);
      if (e.key === 'Escape') {
        if (!from) return false;
        reset(app);
        return true;
      }
      if (!from || e.ctrlKey || e.metaKey || e.altKey) return false;
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        if (st.typed) {
          st.typed = st.typed.slice(0, -1);
          showTyped(app);
        }
        return true;
      }
      if (e.key === 'Enter') {
        const L = parseLength(st.typed);
        st.typed = '';
        showTyped(app);
        if (L === null || L <= 0) return true;
        const toward = st.cursor?.point ?? app.editor.mouse;
        const dx = toward.x - from.x;
        const dy = toward.y - from.y;
        const dir = Math.abs(dx) >= Math.abs(dy) ? { x: Math.sign(dx) || 1, y: 0 } : { x: 0, y: Math.sign(dy) || 1 };
        addPoints(app, [{ x: from.x + dir.x * L, y: from.y + dir.y * L }]);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      drawToolOverlay(app, d, st.cursor, last(app), (from, s) => legsTo(app, from, s, false), opts.settings);
    },
    idleProps: (app): PropSection[] => {
      const s = opts.settings;
      const fields = specFields(
        s,
        (patch) => {
          applyPatch(s, patch);
          app.ui.refreshPanels();
        },
        { resetSizeOnKind: true },
      );
      fields.push({ kind: 'info', label: 'Tip', value: 'Shift draws at any angle; Esc or double-click finishes.' });
      return [{ title: `New ${kindInfo(s.kind).label} ${word}s`, fields }];
    },
  };
}

function drawToolOverlay(app: App, d: DrawingBuilder, cursor: MepSnap | null, from: Vec2 | null, legs: (from: Vec2, s: MepSnap) => Vec2[], settings: RunSpec): void {
  if (!cursor) return;
  if (from) {
    const pts = [from, ...legs(from, cursor)];
    if (pts.length >= 2 && Math.hypot(cursor.point.x - from.x, cursor.point.y - from.y) > 0.5) {
      const run = makeRun('preview', app.levelId, settings.kind, pts, specOf(settings));
      drawRun(d, run, { zoom: app.editor.zoom, metric: isMetric(), heightAboveFloor: heightAboveFloor(app, run), preview: true });
      let L = 0;
      for (let i = 1; i < pts.length; i++) L += Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
      const px = 1 / Math.max(app.editor.zoom, 0.02);
      d.text({ x: cursor.point.x + 14 * px, y: cursor.point.y - 14 * px }, formatLength(L), {
        px: 12,
        bold: true,
        color: PREVIEW,
        bg: 'rgba(255,255,255,0.92)',
        align: 'left',
      });
    }
  }
  // Snap marker (the editor draws its own for grid/wall snaps).
  if (cursor.kind === 'grid') return;
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const p = cursor.point;
  const color = cursor.kind === 'fixture' ? '#9333ea' : cursor.kind === 'vertex' || cursor.kind === 'run' ? '#16a34a' : PREVIEW;
  const r = 5 * px;
  if (cursor.kind === 'vertex' || cursor.kind === 'fixture') d.polygon([{ x: p.x, y: p.y - r }, { x: p.x + r, y: p.y }, { x: p.x, y: p.y + r }, { x: p.x - r, y: p.y }], { stroke: { color, width: 1.5 } });
  else if (cursor.kind === 'run') d.circle(p, r * 0.8, { stroke: { color, width: 1.5 } });
  else {
    d.line({ x: p.x - r, y: p.y }, { x: p.x + r, y: p.y }, { color, width: 1 });
    d.line({ x: p.x, y: p.y - r }, { x: p.x, y: p.y + r }, { color, width: 1 });
  }
}

export const pipeTool = runTool({
  id: 'pipe',
  label: 'Pipe',
  family: 'pipe',
  settings: pipeSettings,
  menu: 'Build/Plumbing',
  order: 60,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 11.5h6.5V4.5h6.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/><circle cx="8" cy="11.5" r="1.4" fill="currentColor"/><circle cx="8" cy="4.5" r="1.4" fill="currentColor"/></svg>',
});

export const ductTool = runTool({
  id: 'duct',
  label: 'Duct',
  family: 'duct',
  settings: ductSettings,
  menu: 'Build/HVAC',
  order: 61,
  icon: '<svg viewBox="0 0 16 16"><path d="M1 4.5h10.5V15M1 9.5h5.5V15" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2.5 9.5l3-5M5.5 9.5l3-5M8 9.5l3.5-3.5M6.5 12l5-3M6.5 15l5-3" fill="none" stroke="currentColor" stroke-width="0.8"/></svg>',
});

/** Switch a tool's new-run kind (used by menu shortcuts like "Hot Water Pipe"). */
export function setToolKind(spec: RunSpec, kind: RunKind): void {
  applyPatch(spec, kindChange(spec, kind, true));
}
