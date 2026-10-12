// Dimension tools (toolbar group "Dimensions", menu Annotate > Dimensions):
// Manual (M), End-to-End, Interior, Angular, Tape Measure; and the commands
// Auto Exterior / Auto Interior Dimensions, delete commands, the Temporary
// Dimensions toggle and the Dimension Defaults dialog.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, dist, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type Wall } from '../../core/model';
import { registerCommand, registerTool, type Field, type PropSection, type Tool } from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { formatAngle, formatLength } from '../../core/units';
import { walkRun, wallU } from './anchors';
import { autoExteriorDims, autoInteriorDims, roomSpan, type NewDimension } from './autodims';
import { anchorWorld, dimStyleOf, resolvedPoints, roundingStep } from './data';
import { dimLabel, formatDim, measureAxis } from './dimgeom';
import { dimDrawStyle, emitDimension, layoutDim } from './draw';
import { annoSnap, drawSnapMarker, isRepeatPress, type AnnoSnap } from './snapping';
import { ARROW_OPTIONS } from './dim-entity';
import type { DimAnchor, Dimension, DimKind } from './types';

const PREVIEW = SELECT_COLOR;

function addDims(app: App, dims: NewDimension[]): string[] {
  const ids: string[] = [];
  if (!dims.length) return ids;
  app.store.commit((d) => {
    d.dimensions ??= [];
    for (const nd of dims) {
      const id = newId('dim');
      d.dimensions.push({ ...nd, id } as Dimension);
      ids.push(id);
    }
  });
  return ids;
}

/** Draw a dimension that is not in the plan yet (tool previews). */
function previewDim(app: App, d: DrawingBuilder, dim: Omit<Dimension, 'id'>): void {
  const world = anchorWorld(app, app.levelId);
  const pts = resolvedPoints(dim as Dimension, world);
  const style = dimDrawStyle(app, dim);
  const L = layoutDim(dim as Dimension, pts, style, roundingStep(app));
  emitDimension(d, L, style, { color: PREVIEW });
}

const ICONS = {
  manual:
    '<svg viewBox="0 0 16 16"><path d="M2 4v8M14 4v8M2 8h12" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M0.8 9.2 3.2 6.8M12.8 9.2l2.4-2.4" stroke="currentColor" stroke-width="1.6"/></svg>',
  endToEnd:
    '<svg viewBox="0 0 16 16"><rect x="2" y="10" width="12" height="3" fill="currentColor"/><path d="M2 3v6M14 3v6M2 5h12" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  interior:
    '<svg viewBox="0 0 16 16"><path d="M1.5 1.5h13v13h-13z" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M3.5 8h9M8 3.5v9" stroke="currentColor" stroke-width="1"/></svg>',
  angular:
    '<svg viewBox="0 0 16 16"><path d="M2 14h12M2 14 11 3" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 14a6 6 0 0 0-1.6-4.2" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  tape:
    '<svg viewBox="0 0 16 16"><rect x="1.5" y="4" width="9" height="9" rx="2" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="6" cy="8.5" r="1.8" fill="none" stroke="currentColor"/><path d="M10.5 11h4v2h-4" fill="currentColor"/></svg>',
};

// ---------------------------------------------------------------------------
// Manual dimension (M): start, end, then place the line.

type Orientation = 'auto' | 'aligned' | 'horizontal' | 'vertical';
const manualSettings: { orientation: Orientation } = { orientation: 'auto' };

const manual = {
  a: null as AnnoSnap | null,
  b: null as AnnoSnap | null,
  hover: null as AnnoSnap | null,
  mouse: null as Vec2 | null,
};

function resetManual(): void {
  manual.a = null;
  manual.b = null;
  manual.hover = null;
}

/** The kind a manual dimension takes with the mouse at m (Auto: horizontal/vertical by where the line is pulled). */
function manualKind(a: Vec2, b: Vec2, m: Vec2): DimKind {
  const o = manualSettings.orientation;
  if (o !== 'auto') return o;
  const dx = Math.abs(b.x - a.x);
  const dy = Math.abs(b.y - a.y);
  // Nearly level or plumb points: measure exactly horizontally / vertically.
  if (dy < 0.5) return 'horizontal';
  if (dx < 0.5) return 'vertical';
  const inX = m.x > Math.min(a.x, b.x) && m.x < Math.max(a.x, b.x);
  const inY = m.y > Math.min(a.y, b.y) && m.y < Math.max(a.y, b.y);
  if (inX && !inY) return 'horizontal';
  if (inY && !inX) return 'vertical';
  return 'aligned';
}

function manualDim(app: App, m: Vec2): Omit<Dimension, 'id'> | null {
  const a = manual.a;
  const b = manual.b;
  if (!a || !b) return null;
  const kind = manualKind(a.point, b.point, m);
  const u = measureAxis(kind, a.point, b.point);
  const offset = Math.round(dot(sub(m, a.point), perp(u)));
  const dim: Omit<Dimension, 'id'> = { levelId: app.levelId, kind, a: { ...a.point }, b: { ...b.point }, offset };
  if (a.anchor || b.anchor) dim.anchors = [a.anchor ?? null, b.anchor ?? null];
  return dim;
}

/** Where the first point was pressed (a drag from it to a release sets the second point). */
let manualPress: { x: number; y: number } | null = null;

const manualTool: Tool = {
  id: 'dim-manual',
  label: 'Manual Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  key: 'm',
  order: 0,
  icon: ICONS.manual,
  hint: () =>
    !manual.a
      ? 'Click the first point to dimension (snaps to wall corners and surfaces, door/window sides and centres, object corners).'
      : !manual.b
        ? 'Click the second point. Shift: 45°/90° only; Ctrl: any angle. Esc goes back.'
        : 'Move to place the dimension line, then click. Esc goes back.',
  deactivate: () => resetManual(),
  pointerDown(app, e) {
    if (e.button !== 0) {
      resetManual();
      return;
    }
    if (isRepeatPress(e)) return;
    if (!manual.a) {
      manual.a = annoSnap(app, e.p);
      manualPress = { ...e.screen };
      return;
    }
    if (!manual.b) {
      const s = annoSnap(app, e.p, { from: manual.a.point, free: e.shift });
      if (dist(s.point, manual.a.point) < 0.5) return;
      manual.b = s;
      manual.hover = null;
      return;
    }
    const dim = manualDim(app, e.p);
    if (dim) addDims(app, [dim]);
    resetManual();
  },
  pointerMove(app, e) {
    manual.mouse = e.p;
    if (!manual.b) manual.hover = annoSnap(app, e.p, { from: manual.a?.point ?? null, free: e.shift });
  },
  // Chief: click and drag between the two points; releasing sets the second point (a click still works too).
  pointerUp(app, e) {
    const press = manualPress;
    manualPress = null;
    if (!press || !manual.a || manual.b || e.button !== 0) return;
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return;
    const s = annoSnap(app, e.p, { from: manual.a.point, free: e.shift });
    if (dist(s.point, manual.a.point) < 0.5) return;
    manual.b = s;
    manual.hover = null;
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && (manual.a || manual.b)) {
      if (manual.b) manual.b = null;
      else manual.a = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (manual.b && manual.mouse) {
      const dim = manualDim(app, manual.mouse);
      if (dim) previewDim(app, d, dim);
      return;
    }
    const h = manual.hover;
    if (manual.a && h && dist(manual.a.point, h.point) > 0.5) {
      previewDim(app, d, { levelId: app.levelId, kind: 'aligned', a: manual.a.point, b: h.point, offset: 0 });
    }
    drawSnapMarker(app, d, h);
    if (manual.a) drawSnapMarker(app, d, manual.a);
  },
  idleProps: () => [
    {
      title: 'New dimensions',
      fields: [
        {
          kind: 'select',
          label: 'Orientation',
          value: manualSettings.orientation,
          options: [
            { value: 'auto', label: 'Automatic (by where you pull the line)' },
            { value: 'aligned', label: 'Aligned with the two points' },
            { value: 'horizontal', label: 'Horizontal' },
            { value: 'vertical', label: 'Vertical' },
          ],
          set: (v) => (manualSettings.orientation = v as Orientation),
        },
      ],
    },
  ],
};
registerTool(manualTool);

// ---------------------------------------------------------------------------
// End-to-End: click a wall to dimension its whole length outside it.

/** The nearest wall to p within reach and the side of it p is on. */
function wallAt(app: App, p: Vec2): { wall: Wall; side: 1 | -1 } | null {
  const tol = 10 / Math.max(app.editor.zoom, 0.05);
  let best: { wall: Wall; side: 1 | -1; d: number } | null = null;
  for (const w of app.store.wallsOn(app.levelId)) {
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d > w.thickness / 2 + tol) continue;
    if (!best || c.d < best.d) best = { wall: w, side: dot(sub(p, w.a), perp(wallU(w))) >= 0 ? 1 : -1, d: c.d };
  }
  return best;
}

/** The dimension for a wall's whole run on its outside face (or the clicked face of an interior wall). */
export function endToEndDim(app: App, w: Wall, clickedSide: 1 | -1): Omit<Dimension, 'id'> | null {
  const world = anchorWorld(app, app.levelId);
  let side = clickedSide;
  const u = wallU(w);
  const n = perp(u);
  const mid = scale(add(w.a, w.b), 0.5);
  const probe = (s: number): boolean => !!app.store.roomAt(app.levelId, add(mid, scale(n, s * (w.thickness / 2 + 3))));
  // Exterior walls are dimensioned on the outside.
  if (probe(1) !== probe(-1)) side = probe(1) ? -1 : 1;
  const ra = walkRun(world.ix, w, 'a', side);
  const rb = walkRun(world.ix, w, 'b', side);
  if (dist(ra.point, rb.point) < 1) return null;
  const anchors: DimAnchor[] = [
    { k: 'wend', w: w.id, end: 'a', side },
    { k: 'wend', w: w.id, end: 'b', side },
  ];
  const du = norm(sub(rb.point, ra.point));
  const off = 30 * dot(scale(n, side), perp(du));
  return { levelId: app.levelId, kind: 'aligned', a: ra.point, b: rb.point, offset: Math.round(off), anchors };
}

const e2e = { hover: null as Omit<Dimension, 'id'> | null };

registerTool({
  id: 'dim-end-to-end',
  label: 'End-to-End Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 1,
  icon: ICONS.endToEnd,
  hint: () => 'Click a wall to dimension its full length (outside for exterior walls, else the side you click).',
  deactivate: () => (e2e.hover = null),
  pointerMove(app, e) {
    const hit = wallAt(app, e.p);
    e2e.hover = hit ? endToEndDim(app, hit.wall, hit.side) : null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = wallAt(app, e.p);
    const dim = hit && endToEndDim(app, hit.wall, hit.side);
    if (dim) addDims(app, [dim]);
    else app.ui.toast('Click on a wall to dimension it.');
  },
  overlay(app, d) {
    if (e2e.hover) previewDim(app, d, e2e.hover);
  },
});

// ---------------------------------------------------------------------------
// Interior: click in a room for its clear width and depth.

const interior = { hover: [] as NewDimension[] };

function interiorDims(app: App, p: Vec2): NewDimension[] {
  const room = app.store.roomAt(app.levelId, p);
  if (!room || !pointInPolygon(p, room.inner)) return [];
  const world = anchorWorld(app, app.levelId);
  const out: NewDimension[] = [];
  for (const axis of ['h', 'v'] as const) {
    const dd = roomSpan(room, world.ix, p, axis);
    if (dd) out.push(dd);
  }
  return out;
}

registerTool({
  id: 'dim-interior',
  label: 'Interior Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 2,
  icon: ICONS.interior,
  hint: () => 'Click inside a room to dimension its clear width and depth through that point.',
  deactivate: () => (interior.hover = []),
  pointerMove(app, e) {
    interior.hover = interiorDims(app, e.snap({ joints: false, walls: false, points: false }).point);
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const dims = interiorDims(app, e.snap({ joints: false, walls: false, points: false }).point);
    if (dims.length) addDims(app, dims);
    else app.ui.toast('Click inside a room.');
  },
  overlay(app, d) {
    for (const dd of interior.hover) previewDim(app, d, dd);
  },
});

// ---------------------------------------------------------------------------
// Angular: vertex, a point on the first side, then a point on the second.

const ang = { c: null as AnnoSnap | null, a: null as AnnoSnap | null, hover: null as AnnoSnap | null };

registerTool({
  id: 'dim-angular',
  label: 'Angular Dimension',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 3,
  icon: ICONS.angular,
  hint: () =>
    !ang.c ? 'Click the vertex of the angle (e.g. a wall corner).' : !ang.a ? 'Click a point on the first side.' : 'Click a point on the second side; the arc passes through it.',
  deactivate() {
    ang.c = null;
    ang.a = null;
    ang.hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      ang.c = null;
      ang.a = null;
      return;
    }
    if (isRepeatPress(e)) return;
    if (!ang.c) {
      ang.c = annoSnap(app, e.p, { objects: true });
      return;
    }
    const s = annoSnap(app, e.p, { from: ang.c.point, free: e.shift });
    if (dist(s.point, ang.c.point) < 1) return;
    if (!ang.a) {
      ang.a = s;
      return;
    }
    const dim: NewDimension = {
      levelId: app.levelId,
      kind: 'angular',
      a: { ...ang.a.point },
      b: { ...s.point },
      c: { ...ang.c.point },
      offset: Math.round(dist(s.point, ang.c.point)),
    };
    if (ang.a.anchor || s.anchor || ang.c.anchor) dim.anchors = [ang.a.anchor ?? null, s.anchor ?? null, ang.c.anchor ?? null];
    addDims(app, [dim]);
    ang.c = null;
    ang.a = null;
  },
  pointerMove(app, e) {
    ang.hover = annoSnap(app, e.p, { from: ang.c?.point ?? null, free: e.shift });
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && ang.c) {
      if (ang.a) ang.a = null;
      else ang.c = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const h = ang.hover;
    if (ang.c && ang.a && h && dist(h.point, ang.c.point) > 1) {
      previewDim(app, d, { levelId: app.levelId, kind: 'angular', a: ang.a.point, b: h.point, c: ang.c.point, offset: dist(h.point, ang.c.point) });
    } else if (ang.c && h) d.line(ang.c.point, h.point, { color: PREVIEW, width: 1, dash: [4, 3] });
    drawSnapMarker(app, d, h);
    if (ang.c) drawSnapMarker(app, d, ang.c);
  },
});

// ---------------------------------------------------------------------------
// Tape measure: a temporary measurement, not saved.

const tape = { a: null as AnnoSnap | null, b: null as AnnoSnap | null, dragging: false, done: false };

function tapeText(a: Vec2, b: Vec2): string {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const deg = (Math.atan2(-dy, dx) * 180) / Math.PI;
  return `Distance ${formatLength(dist(a, b))}   ΔX ${formatLength(Math.abs(dx))}   ΔY ${formatLength(Math.abs(dy))}   Angle ${formatAngle(Math.round(((deg + 360) % 360) * 10) / 10)}`;
}

registerTool({
  id: 'dim-tape',
  label: 'Tape Measure',
  group: 'dimensions',
  menu: 'Annotate/Dimensions',
  order: 4,
  icon: ICONS.tape,
  hint: (app) => (tape.a && tape.b ? tapeText(tape.a.point, tape.b.point) : app.tool === 'dim-tape' ? 'Drag (or click twice) to measure between two points. Nothing is added to the plan.' : 'Tape Measure'),
  deactivate(app) {
    tape.a = null;
    tape.b = null;
    app.editor.setLengthEntry(null);
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const s = annoSnap(app, e.p);
    if (tape.a && !tape.done && !tape.dragging) {
      tape.b = annoSnap(app, e.p, { from: tape.a.point, free: e.shift });
      tape.done = true;
      return;
    }
    tape.a = s;
    tape.b = null;
    tape.done = false;
    tape.dragging = true;
  },
  pointerMove(app, e) {
    if (tape.a && !tape.done) {
      tape.b = annoSnap(app, e.p, { from: tape.a.point, free: e.shift });
      app.editor.setLengthEntry(`${formatLength(dist(tape.a.point, tape.b.point))}`);
    }
  },
  pointerUp(_app, e) {
    if (!tape.dragging) return;
    tape.dragging = false;
    if (tape.a && tape.b && dist(tape.a.point, tape.b.point) > 0.5 && dist(e.p, tape.a.point) > 0.5) tape.done = true;
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && tape.a) {
      tape.a = null;
      tape.b = null;
      app.editor.setLengthEntry(null);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const a = tape.a;
    const b = tape.b;
    if (a) drawSnapMarker(app, d, a);
    if (!a || !b || dist(a.point, b.point) < 0.5) return;
    const px = 1 / Math.max(app.editor.zoom, 0.05);
    d.line(a.point, b.point, { color: '#d97706', width: 1.5, dash: [6, 3] });
    for (const p of [a.point, b.point]) d.circle(p, 3 * px, { fill: '#d97706' });
    d.text(scale(add(a.point, b.point), 0.5), formatLength(dist(a.point, b.point)), {
      px: 13,
      bold: true,
      color: '#9a4f06',
      bg: 'rgba(255,255,255,0.94)',
    });
    if (!tape.done) drawSnapMarker(app, d, b);
  },
});

// ---------------------------------------------------------------------------
// Commands

export function runAutoExterior(app: App, levelId = app.levelId): number {
  const store = app.store;
  const world = anchorWorld(app, levelId);
  const style = dimStyleOf(store.data.settings);
  const dims = autoExteriorDims(
    {
      levelId,
      ix: world.ix,
      footprints: store.footprints(levelId),
      exteriorWallIds: new Set(store.exteriorWalls(levelId).map((w) => w.id)),
      openings: store.openingsOn(levelId),
    },
    { firstOffset: style.firstOffset, separation: style.separation },
  );
  store.commit((d) => {
    d.dimensions = (d.dimensions ?? []).filter((x) => !(x.levelId === levelId && x.auto && x.autoKind === 'exterior'));
    for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
  });
  return dims.length;
}

export function runAutoInterior(app: App, levelId = app.levelId): number {
  const store = app.store;
  const world = anchorWorld(app, levelId);
  const dims = autoInteriorDims(store.rooms(levelId), world.ix);
  store.commit((d) => {
    d.dimensions = (d.dimensions ?? []).filter((x) => !(x.levelId === levelId && x.auto && x.autoKind === 'interior'));
    for (const nd of dims) d.dimensions.push({ ...nd, id: newId('dim') } as Dimension);
  });
  return dims.length;
}

registerCommand({
  id: 'annotate.autoExterior',
  label: 'Auto Exterior Dimensions',
  menu: 'Annotate/Dimensions',
  order: 20,
  separator: true,
  run(app) {
    if (!app.store.rooms(app.levelId).length) {
      app.ui.toast('Auto Exterior Dimensions need at least one room enclosed by walls on this floor.', 'error');
      return;
    }
    const n = runAutoExterior(app);
    app.ui.toast(n ? `Added ${n} exterior dimension lines on ${app.level().name}.` : 'No exterior walls to dimension on this floor.', n ? 'success' : 'info');
  },
});

registerCommand({
  id: 'annotate.autoInterior',
  label: 'Auto Interior Dimensions',
  menu: 'Annotate/Dimensions',
  order: 21,
  run(app) {
    const n = runAutoInterior(app);
    app.ui.toast(n ? `Added ${n} room dimensions on ${app.level().name}.` : 'No rooms to dimension on this floor.', n ? 'success' : 'info');
  },
});

registerCommand({
  id: 'annotate.deleteAutoDims',
  label: 'Delete Auto Dimensions',
  menu: 'Annotate/Dimensions',
  order: 22,
  enabled: (app) => !!app.store.data.dimensions?.some((x) => x.levelId === app.levelId && x.auto),
  run(app) {
    app.store.commit((d) => {
      d.dimensions = (d.dimensions ?? []).filter((x) => !(x.levelId === app.levelId && x.auto));
    });
  },
});

registerCommand({
  id: 'annotate.deleteAllDims',
  label: 'Delete All Dimensions on This Floor…',
  menu: 'Annotate/Dimensions',
  order: 23,
  enabled: (app) => !!app.store.data.dimensions?.some((x) => x.levelId === app.levelId),
  async run(app) {
    const n = app.store.data.dimensions?.filter((x) => x.levelId === app.levelId).length ?? 0;
    if (!(await app.ui.confirm(`Delete all ${n} dimensions on ${app.level().name}?`, 'Delete'))) return;
    app.store.commit((d) => {
      d.dimensions = (d.dimensions ?? []).filter((x) => x.levelId !== app.levelId);
    });
  },
});

export const TEMP_DIMS_PREF = 'temporaryDimensions';

export function tempDimsOn(app: App): boolean {
  return app.prefs.get(TEMP_DIMS_PREF) !== false;
}

registerCommand({
  id: 'annotate.tempDims',
  label: 'Temporary Dimensions',
  menu: 'Annotate/Dimensions',
  order: 30,
  separator: true,
  checked: (app) => tempDimsOn(app),
  run: (app) => app.prefs.set(TEMP_DIMS_PREF, !tempDimsOn(app)),
});

/** Fields for the plan's dimension defaults (Default Settings and the Dimension Defaults dialog). */
export function dimDefaultsFields(app: App): Field[] {
  const s = dimStyleOf(app.store.data.settings);
  const set = (fn: (x: ReturnType<typeof dimStyleOf>) => void): void =>
    app.store.commit((d) => {
      const cur = dimStyleOf(d.settings);
      fn(cur);
      d.settings.dimStyle = cur;
    });
  return [
    { kind: 'length', label: 'Text size', value: s.textSize, min: 1, max: 48, set: (v) => set((x) => (x.textSize = v)) },
    { kind: 'select', label: 'Arrows', value: s.arrow, options: ARROW_OPTIONS, set: (v) => set((x) => (x.arrow = v as typeof x.arrow)) },
    { kind: 'length', label: 'Extension gap', value: s.extGap, min: 0, max: 24, set: (v) => set((x) => (x.extGap = v)) },
    { kind: 'length', label: 'Extension past line', value: s.extOver, min: 0, max: 24, set: (v) => set((x) => (x.extOver = v)) },
    { kind: 'length', label: 'Auto: first line offset', value: s.firstOffset, min: 6, max: 240, set: (v) => set((x) => (x.firstOffset = v)) },
    { kind: 'length', label: 'Auto: line separation', value: s.separation, min: 6, max: 120, set: (v) => set((x) => (x.separation = v)) },
    { kind: 'color', label: 'Colour', value: s.color, set: (v) => set((x) => (x.color = v)) },
    { kind: 'info', label: 'Example', value: dimLabel(150.5) + '  ·  ' + formatDim(144) },
  ];
}

registerCommand({
  id: 'annotate.dimDefaults',
  label: 'Dimension Defaults…',
  menu: 'Annotate/Dimensions',
  order: 31,
  async run(app) {
    const sections: PropSection[] = [{ title: 'Dimensions', fields: dimDefaultsFields(app) }];
    await app.ui.dialog({
      title: 'Dimension Defaults',
      body: 'These settings apply to every dimension in this plan that does not override them. Changes can be undone.',
      sections,
      width: '440px',
      buttons: [{ id: 'ok', label: 'Close', primary: true }],
    });
  },
});
