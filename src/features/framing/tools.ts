// The Build > Framing drawing tools (Chief Architect's manual framing):
// Joist, Rafter, Roof Beam, Blocking, General Framing, Bearing Line, Joist
// Direction, Roof Truss, Floor/Ceiling Truss and Girder Truss are drawn like
// a CAD line (click the start and the end, or click and drag; type a length
// and press Enter); a Framing Reference Marker is placed with one click.
// Joists keep to the floor or ceiling platform they are drawn in and rafters
// and roof beams to their roof plane, until a height is typed.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, norm, scale, sub, v, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerTool, registerToolGroup, type PropSection, type ToolPointer } from '../../core/registry';
import { parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { platformAt } from './floors';
import { lumber } from './lumber';
import { at3, UP, type Member } from './members';
import { LINE_NAMES, storeMember, type FramingLine, type FramingLineKind, type StoredMember } from './objects';
import { drawFramingLine } from './plan2d';
import { roofFramingAt } from './roofs';
import { framingSettings } from './settings';
import { revealFramingIn2D } from './view';

registerToolGroup({ id: 'framing', label: 'Framing', order: 46 });

const PREVIEW = '#2f7de1';

type MemberKind = 'joist' | 'rafter' | 'roof-beam' | 'general';

interface ToolSpec {
  id: string;
  label: string;
  order: number;
  description: string;
  /** What the tool makes: a framing line, or a stored member. */
  make: { line: FramingLineKind } | { member: MemberKind };
  /** Status-bar hint before the first click. */
  start: string;
}

/** The tool ids, in Chief's Build > Framing menu order. */
export const FRAMING_TOOL_IDS = {
  joist: 'framing-joist',
  rafter: 'framing-rafter',
  roofBeam: 'framing-roof-beam',
  blocking: 'framing-blocking',
  general: 'framing-general',
  bearingLine: 'framing-bearing-line',
  joistDirection: 'framing-joist-direction',
  roofTruss: 'framing-roof-truss',
  floorTruss: 'framing-floor-truss',
  girderTruss: 'framing-girder-truss',
  marker: 'framing-ref-marker',
} as const;

const state = {
  start: null as Vec2 | null,
  cursor: null as Vec2 | null,
  downScreen: null as Vec2 | null,
  typed: '',
};

function reset(app: App): void {
  state.start = null;
  state.downScreen = null;
  state.typed = '';
  app.editor.setLengthEntry(null);
  app.editor.requestDraw();
}

/** A stored member drawn by hand between plan points a and b; null (with a message) when it can't go there. */
export function drawnMember(app: App, kind: MemberKind, a: Vec2, b: Vec2): StoredMember | null {
  const store = app.store;
  const s = framingSettings(store.data.settings);
  const mid = scale(add(a, b), 0.5);
  const id = newId('fm');
  const make = (m: Omit<Member, 'width' | 'depth' | 'depthDir'> & Partial<Pick<Member, 'width' | 'depth' | 'depthDir'>>): Member => {
    const lum = lumber(m.size);
    return { width: lum.width, depth: lum.depth, depthDir: UP, ...m };
  };
  if (kind === 'joist') {
    const plat = platformAt(store, s, app.levelId, mid);
    if (!plat) return null;
    const lum = lumber(plat.size);
    const y = plat.top - lum.depth / 2;
    const m = make({ role: plat.kind === 'floor' ? 'floor-joist' : 'ceiling-joist', group: plat.kind, size: plat.size, a: at3(a, y), b: at3(b, y), levelId: app.levelId, planLevelId: app.levelId });
    return { ...storeMember(m, id), follow: 'platform' };
  }
  if (kind === 'rafter' || kind === 'roof-beam') {
    const rf = roofFramingAt(store, mid);
    if (!rf) {
      app.ui.toast(`${kind === 'rafter' ? 'Rafters' : 'Roof beams'} are drawn within a roof plane.`, 'error');
      return null;
    }
    const size = kind === 'rafter' ? rf.size : s.roofBeamSize;
    const lum = lumber(size);
    const width = kind === 'rafter' ? lum.width : lum.width * s.roofBeamPlies;
    const m = make({ role: kind === 'rafter' ? 'rafter' : 'roof-beam', group: 'roof', size, a: at3(a, rf.top), b: at3(b, rf.top), width, levelId: rf.plane.levelId, planLevelId: rf.plane.levelId });
    const sm: StoredMember = { ...storeMember(m, id), follow: 'roof' };
    if (kind === 'roof-beam' && s.roofBeamPlies > 1) sm.plies = s.roofBeamPlies;
    return sm;
  }
  // General framing: a horizontal member with its top at the ceiling.
  const level = app.level();
  const lum = lumber(s.generalFramingSize);
  const y = level.elevation + level.height - lum.depth / 2;
  return storeMember(make({ role: 'general-framing', group: 'general', size: s.generalFramingSize, a: at3(a, y), b: at3(b, y), levelId: app.levelId, planLevelId: app.levelId }), id);
}

function finish(app: App, spec: ToolSpec, a: Vec2, b: Vec2): void {
  if (dist(a, b) < 6) return;
  if ('line' in spec.make) {
    const line: FramingLine = { id: newId('fl'), kind: spec.make.line, levelId: app.levelId, a: { ...a }, b: { ...b } };
    if (line.kind === 'girder-truss') line.plies = 2;
    app.store.commit((d) => (d.framingLines ??= []).push(line));
    if (line.kind === 'blocking' || line.kind.endsWith('truss')) revealFramingIn2D(app);
    return;
  }
  const sm = drawnMember(app, spec.make.member, a, b);
  if (!sm) return;
  app.store.commit((d) => (d.framingMembers ??= []).push(sm));
  revealFramingIn2D(app);
}

function preview(app: App, spec: ToolSpec, d: DrawingBuilder, a: Vec2, b: Vec2): void {
  if ('line' in spec.make) {
    drawFramingLine(d, { id: '', kind: spec.make.line, levelId: app.levelId, a, b }, LINE_NAMES[spec.make.line], app.editor.zoom, PREVIEW);
  } else {
    const n = scale({ x: -(b.y - a.y), y: b.x - a.x }, 0.75 / Math.max(1e-6, dist(a, b)));
    d.polygon([add(a, n), add(b, n), sub(b, n), sub(a, n)], { stroke: { color: PREVIEW, width: 1 }, fill: 'rgba(47,125,225,0.15)' });
  }
  lengthDimension(app, d, a, b, 3);
}

function lineTool(spec: ToolSpec): void {
  const snap = (e: ToolPointer): Vec2 => e.snap({ from: state.start, free: e.shift }).point;
  registerTool({
    id: spec.id,
    label: spec.label,
    group: 'framing',
    menu: 'Build/Framing',
    order: spec.order,
    description: spec.description,
    cursor: 'crosshair',
    hint: () =>
      state.start
        ? `Click (or release) at the other end of the ${spec.label.toLowerCase()}, or type a length and press Enter. Shift: 45°/90° only; Ctrl: any angle. Esc cancels.`
        : spec.start,
    activate: () => {
      state.start = null;
    },
    deactivate: (app) => reset(app),
    pointerDown(app, e) {
      if (e.button === 2) {
        reset(app);
        return;
      }
      const p = snap(e);
      if (!state.start) {
        state.start = p;
        state.cursor = p;
        state.downScreen = { ...e.screen };
        return;
      }
      const a = state.start;
      reset(app);
      finish(app, spec, a, p);
    },
    pointerMove(app, e) {
      state.cursor = snap(e);
      app.editor.requestDraw();
    },
    pointerUp(app, e) {
      // Click and drag: releasing away from the start ends the line.
      if (!state.start || !state.downScreen) return;
      const moved = Math.hypot(e.screen.x - state.downScreen.x, e.screen.y - state.downScreen.y);
      state.downScreen = null;
      if (moved < 6) return;
      const a = state.start;
      const p = snap(e);
      reset(app);
      finish(app, spec, a, p);
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        if (!state.start) return false;
        reset(app);
        return true;
      }
      if (!state.start || e.ctrlKey || e.metaKey || e.altKey) return false;
      if (/^[0-9.'"/ \-]$/.test(e.key) && !(e.key === ' ' && !state.typed)) {
        state.typed += e.key;
        app.editor.setLengthEntry(`Length: ${state.typed}`);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        state.typed = state.typed.slice(0, -1);
        app.editor.setLengthEntry(state.typed ? `Length: ${state.typed}` : null);
        return true;
      }
      if (e.key === 'Enter') {
        const L = parseLength(state.typed);
        const a = state.start;
        if (L && L > 0) {
          let dir = norm(sub(state.cursor ?? app.editor.mouse, a));
          if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
          reset(app);
          finish(app, spec, a, add(a, scale(dir, L)));
        } else reset(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = state.start;
      const b = state.cursor;
      if (!a || !b || dist(a, b) < 0.5) return;
      preview(app, spec, d, a, b);
    },
    idleProps: (app) => toolDefaults(app),
  });
}

/** The Properties shown while a framing tool is active: where its defaults come from. */
function toolDefaults(app: App): PropSection[] {
  return [
    {
      title: 'Framing defaults',
      fields: [
        { kind: 'info', label: 'Sizes', value: 'Joists and rafters take the size of their platform or roof plane.' },
        { kind: 'button', label: 'Build Framing…', run: () => app.runCommand('framing.settings') },
      ],
    },
  ];
}

const TOOLS: ToolSpec[] = [
  {
    id: FRAMING_TOOL_IDS.joist,
    label: 'Joist',
    order: 60,
    make: { member: 'joist' },
    description: 'Draw a floor or ceiling joist within a platform: a floor joist where there is a floor above, else a ceiling joist.',
    start: 'Joist: click and drag within a floor or ceiling platform (a floor joist under a floor above, else a ceiling joist).',
  },
  {
    id: FRAMING_TOOL_IDS.rafter,
    label: 'Rafter',
    order: 61,
    make: { member: 'rafter' },
    description: 'Draw a rafter within a roof plane; it follows the plane’s pitch.',
    start: 'Rafter: click and drag within a roof plane.',
  },
  {
    id: FRAMING_TOOL_IDS.roofBeam,
    label: 'Roof Beam',
    order: 62,
    make: { member: 'roof-beam' },
    description: 'Draw a beam across the rafters, directly under them.',
    start: 'Roof Beam: click and drag across the rafters of a roof plane.',
  },
  {
    id: FRAMING_TOOL_IDS.blocking,
    label: 'Blocking',
    order: 63,
    make: { line: 'blocking' },
    description: 'Draw a run of blocking across joists or rafters: a block between each pair it crosses.',
    start: 'Blocking: click and drag across the joists or rafters to block.',
  },
  {
    id: FRAMING_TOOL_IDS.general,
    label: 'General Framing',
    order: 64,
    make: { member: 'general' },
    description: 'Draw a generic horizontal framing member anywhere (its top at the ceiling).',
    start: 'General Framing: click and drag to draw a framing member.',
  },
  {
    id: FRAMING_TOOL_IDS.bearingLine,
    label: 'Bearing Line',
    order: 65,
    make: { line: 'bearing-line' },
    description: 'Joists lap or butt where they cross a Bearing Line instead of spanning wall to wall. Draw it right through the platform.',
    start: 'Bearing Line: click and drag from outside the platform, right through it.',
  },
  {
    id: FRAMING_TOOL_IDS.joistDirection,
    label: 'Joist Direction',
    order: 66,
    make: { line: 'joist-direction' },
    description: 'Joists in the floor or ceiling platform this line is drawn in run parallel to it.',
    start: 'Joist Direction: click and drag inside one floor or ceiling platform, the way the joists should run.',
  },
  {
    id: FRAMING_TOOL_IDS.roofTruss,
    label: 'Roof Truss',
    order: 67,
    make: { line: 'roof-truss' },
    description: 'Draw a roof truss across one or more roof planes; it is built from the planes above it.',
    start: 'Roof Truss: click and drag across the roof planes, wall to wall.',
  },
  {
    id: FRAMING_TOOL_IDS.floorTruss,
    label: 'Floor/Ceiling Truss',
    order: 68,
    make: { line: 'floor-truss' },
    description: 'Draw a parallel-chord floor or ceiling truss within a platform.',
    start: 'Floor/Ceiling Truss: click and drag within a floor or ceiling platform.',
  },
  {
    id: FRAMING_TOOL_IDS.girderTruss,
    label: 'Girder Truss',
    order: 69,
    make: { line: 'girder-truss' },
    description: 'Draw a multi-ply girder truss across the roof planes.',
    start: 'Girder Truss: click and drag across the roof planes, wall to wall.',
  },
];

for (const t of TOOLS) lineTool(t);

// ---------------------------------------------------------------------------
// Framing Reference Marker: one click.

let markerHover: Vec2 | null = null;

registerTool({
  id: FRAMING_TOOL_IDS.marker,
  label: 'Framing Reference Marker',
  group: 'framing',
  menu: 'Build/Framing',
  order: 70,
  description: 'Place the point that automatic joist (and, if set, rafter) layout starts from. The first marker on a floor is used.',
  cursor: 'crosshair',
  hint: () => 'Framing Reference Marker: click to place (typically the outside corner of the exterior wall framing).',
  deactivate: () => {
    markerHover = null;
  },
  pointerMove(app, e) {
    markerHover = e.snap({}).point;
    app.editor.requestDraw();
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      app.setTool('select');
      return;
    }
    const p = e.snap({}).point;
    const line: FramingLine = { id: newId('fl'), kind: 'reference-marker', levelId: app.levelId, a: { ...p }, b: { ...p } };
    app.store.commit((d) => (d.framingLines ??= []).push(line));
    app.ui.toast('Framing Reference Marker placed. Check Use Framing Reference in Build Framing for the floors that should use it.');
    app.setTool('select');
  },
  keyDown(app, e) {
    if (e.key === 'Escape') {
      app.setTool('select');
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (markerHover) drawFramingLine(d, { id: '', kind: 'reference-marker', levelId: app.levelId, a: markerHover, b: markerHover }, null, app.editor.zoom, PREVIEW);
  },
});
