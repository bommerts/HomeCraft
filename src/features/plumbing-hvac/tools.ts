// The Pipe and Duct tools: click points to draw a run. Legs stay square;
// hold Shift for 45° legs, Ctrl for any angle (Chief's hold keys). Clicking
// a pipe end, a fixture connection or another run adds the elbows needed to
// get there. Each click is one undo step; double-click, right-click or Esc
// finishes. Typing a length and Enter places the next point at that
// distance. Starting on the free end of a run of the same size continues it.
//
// What the tools draw comes from the plan's Pipe/Duct defaults per system
// (Default Settings > Plumbing and HVAC, also opened by double-clicking the
// toolbar button); the system drawn next is chosen by the menu item.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import type { PropSection, Tool, ToolPointer } from '../../core/registry';
import { openDefaults, openDefaultsSection } from '../../core/ui/defaults-dialog';
import { formatLength, isMetric, parseLength } from '../../core/units';
import { drawRun } from './draw2d';
import { specFields, type RunSpec } from './fields';
import { builtinDefaults, diagLegs, ductShape, kindInfo, makeRun, orthoLegs, pipeMaterial, sizeText, type MepRun, type RunKind } from './model';
import { angleModeOf, ensureRuns, findRun, heightAboveFloor, runById, runsOn, snapMep, type AngleMode, type MepSnap } from './store';

const PREVIEW = '#2f7de1';

/** The system each tool draws next (for the session; set by the menu items and the System field). */
export const toolKind: Record<'pipe' | 'duct', RunKind> = { pipe: 'cold', duct: 'supply-duct' };

/** A system's tool defaults: built in, overridden by the plan's Default Settings. */
export function kindDefaults(d: PlanData, kind: RunKind): RunSpec {
  return { kind, ...builtinDefaults(kind), ...(d.settings.mepDefaults?.[kind] ?? {}) };
}

/** Change a system's defaults (one undo step, saved with the plan). */
export function setKindDefaults(app: App, kind: RunKind, patch: Partial<RunSpec>): void {
  app.store.commit((d) => {
    const all = (d.settings.mepDefaults ??= {});
    const cur: Record<string, unknown> = { ...(all[kind] ?? {}) };
    for (const [k, v] of Object.entries(patch)) {
      if (k === 'kind') continue;
      if (v === undefined) delete cur[k];
      else cur[k] = v;
    }
    all[kind] = cur;
  });
}

/** Default Settings section id of a system's defaults. */
export const defaultsId = (kind: RunKind): string => `mep-defaults-${kind}`;

/** Open a system's defaults dialog (Default Settings > Plumbing and HVAC > ...). */
export function openKindDefaults(app: App, kind: RunKind): void {
  openDefaultsSection(defaultsId(kind), app);
}

/** Open Default Settings at the Plumbing and HVAC category, the given system selected. */
export function openMepDefaults(app: App, kind: RunKind): void {
  openDefaults(defaultsId(kind), app);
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

/** "3/4" PEX cold water pipe in the floor joists". */
export function specText(s: RunSpec, metric = isMetric()): string {
  const info = kindInfo(s.kind);
  const run = makeRun('spec', '', s.kind, [], specOf(s));
  const what = info.family === 'pipe' ? `${pipeMaterial(s).label} ${info.title.toLowerCase()}` : `${ductShape(s) === 'rect' ? 'rectangular' : 'round'} ${info.title.toLowerCase()}`;
  const where = s.elevation === 'custom' ? `${formatLength(s.z ?? 48)} above the floor` : s.elevation === 'ceiling' ? 'in the ceiling' : 'in the floor joists';
  return `${sizeText(run, metric)} ${what} ${where}`;
}

interface ToolOpts {
  id: string;
  label: string;
  family: 'pipe' | 'duct';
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
    /** The fixture connection the new run starts on, if any. */
    startAttach: undefined as string | undefined,
    cursor: null as MepSnap | null,
    angles: 'ortho' as AngleMode,
    typed: '',
  };
  let subscribed = false;
  const word = opts.family === 'duct' ? 'duct' : 'pipe';
  const spec = (app: App): RunSpec => kindDefaults(app.store.data, toolKind[opts.family]);

  const reset = (app: App): void => {
    st.runId = null;
    st.atStart = false;
    st.start = null;
    st.startAttach = undefined;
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
  const legsTo = (app: App, from: Vec2, s: MepSnap, angles: AngleMode): Vec2[] => {
    if (angles === 'free' || s.kind === 'ortho' || s.kind === 'diag' || s.kind === 'align') return [s.point];
    return angles === 'diag' ? diagLegs(from, s.point) : orthoLegs(from, s.point, prevDir(app));
  };

  /** A same-size run whose free end (no riser) is at p, to continue drawing from. */
  const joinable = (app: App, p: Vec2): { id: string; atStart: boolean } | null => {
    const s = spec(app);
    for (const r of runsOn(app, app.levelId)) {
      if (!sameSpec(r, s)) continue;
      const a = r.pts[0];
      const b = r.pts[r.pts.length - 1];
      if (Math.hypot(b.x - p.x, b.y - p.y) < 0.5 && r.riseEnd === undefined) return { id: r.id, atStart: false };
      if (Math.hypot(a.x - p.x, a.y - p.y) < 0.5 && r.riseStart === undefined) return { id: r.id, atStart: true };
    }
    return null;
  };

  /** Add points after the current end; `attach` is the fixture connection the last one lands on. */
  const addPoints = (app: App, pts: Vec2[], attach?: string): void => {
    const from = last(app);
    if (!from) return;
    const clean = pts.filter((p, i) => Math.hypot(p.x - (i ? pts[i - 1] : from).x, p.y - (i ? pts[i - 1] : from).y) > 0.25);
    if (!clean.length) return;
    const s = spec(app);
    app.store.commit((d) => {
      if (st.runId) {
        const r = findRun(d, st.runId);
        if (!r) return;
        const end = st.atStart ? 'startAt' : 'endAt';
        if (st.atStart) r.pts.unshift(...[...clean].reverse());
        else r.pts.push(...clean);
        if (attach) r[end] = attach;
        else delete r[end];
        return;
      }
      const run = makeRun(newId('run'), app.levelId, s.kind, [from, ...clean], specOf(s));
      if (st.startAttach) run.startAt = st.startAttach;
      if (attach) run.endAt = attach;
      ensureRuns(d).push(run);
      st.runId = run.id;
      st.atStart = false;
    });
    st.typed = '';
    showTyped(app);
  };

  const click = (app: App, s: MepSnap, angles: AngleMode): void => {
    const from = last(app);
    if (!from) {
      const join = joinable(app, s.point);
      if (join) {
        st.runId = join.id;
        st.atStart = join.atStart;
      } else {
        st.start = { ...s.point };
        st.startAttach = s.attach;
      }
      return;
    }
    if (Math.hypot(s.point.x - from.x, s.point.y - from.y) < 0.5) return;
    addPoints(app, legsTo(app, from, s, angles), s.attach);
  };

  const snapAt = (app: App, e: ToolPointer): MepSnap => {
    st.angles = angleModeOf(e);
    return snapMep(app, e, { from: last(app), angles: st.angles, system: kindInfo(toolKind[opts.family]).system });
  };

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
        ? `Click the next point (or type a length and press Enter). Legs stay square; hold Shift for 45° legs, Ctrl for any angle. Double-click, right-click or Esc finishes the ${word}.`
        : `Click to start a ${specText(spec(app))}. Start on the end of a matching ${word} to continue it. Double-click the toolbar button to change the ${word} defaults.`,
    activate(app) {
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
      click(app, s, st.angles);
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
        let dir: Vec2;
        if (st.angles === 'ortho') dir = Math.abs(dx) >= Math.abs(dy) ? { x: Math.sign(dx) || 1, y: 0 } : { x: 0, y: Math.sign(dy) || 1 };
        else {
          const step = st.angles === 'diag' ? Math.PI / 4 : 0;
          const a = Math.atan2(dy, dx);
          const ang = step ? Math.round(a / step) * step : a;
          dir = Math.hypot(dx, dy) < 1e-6 ? { x: 1, y: 0 } : { x: Math.cos(ang), y: Math.sin(ang) };
        }
        const r = (n: number): number => Math.round(n * 1000) / 1000;
        addPoints(app, [{ x: r(from.x + dir.x * L), y: r(from.y + dir.y * L) }]);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      drawToolOverlay(app, d, st.cursor, last(app), (from, s) => legsTo(app, from, s, st.angles), spec(app));
    },
    idleProps: (app): PropSection[] => {
      const s = spec(app);
      const fields = specFields(
        s,
        (patch) => {
          if (patch.kind && patch.kind !== s.kind) {
            toolKind[opts.family] = patch.kind;
            app.ui.refreshPanels();
            app.editor.requestDraw();
            return;
          }
          setKindDefaults(app, s.kind, patch);
        },
        { resetSizeOnKind: true },
      );
      fields.push(
        { kind: 'info', label: 'Tip', value: 'Legs stay square; Shift: 45°; Ctrl: any angle. Esc or double-click finishes. These are the plan’s defaults for this system.' },
        { kind: 'button', label: `${kindInfo(s.kind).title} Defaults…`, run: () => openKindDefaults(app, s.kind) },
      );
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
  menu: 'Build/Plumbing',
  order: 60,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 11.5h6.5V4.5h6.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linejoin="round"/><circle cx="8" cy="11.5" r="1.4" fill="currentColor"/><circle cx="8" cy="4.5" r="1.4" fill="currentColor"/></svg>',
});

export const ductTool = runTool({
  id: 'duct',
  label: 'Duct',
  family: 'duct',
  menu: 'Build/HVAC',
  order: 61,
  icon: '<svg viewBox="0 0 16 16"><path d="M1 4.5h10.5V15M1 9.5h5.5V15" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2.5 9.5l3-5M5.5 9.5l3-5M8 9.5l3.5-3.5M6.5 12l5-3M6.5 15l5-3" fill="none" stroke="currentColor" stroke-width="0.8"/></svg>',
});
