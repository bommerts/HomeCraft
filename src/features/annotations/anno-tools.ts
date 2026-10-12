// Text tools (CAD > Text, toolbar parent "Text"), as in Chief X18:
//  Text            click: the Text Specification dialog opens; type, OK.
//  Rich Text       drag a box and type in place with the Edit Bar; a click
//                  opens the Rich Text Specification dialog.
//  Callout         click (or drag from what it points at): its dialog opens.
//  Marker          click: Point Marker / Test Boring / Level Line dialog.
//  Note            click (or drag from a tip): the Note dialog; numbered,
//                  listed in a Note Schedule (Tools > Schedules).
//  Leader Line     drag from the arrow tip to a bend, click where the text
//                  goes: Rich Text with the arrow attached.
//  Text Line with Arrow  click points; started on a text it attaches to it.
//  Label (OURS), North Pointer, Revision Cloud.
// New objects follow Default Settings > Text, Callouts and Markers.

import { getApp, type App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { dist, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerTool, type PropSection } from '../../core/registry';
import { hitTest, SELECT_COLOR } from '../../core/render2d';
import { formatAngle } from '../../core/units';
import { rectCorners } from '../cad-tools/geom';
import { annoOfKind, findAnno, hintField, noteTypesOf, textSizeDefault, textStyleById, textStylesOf } from './data';
import { drawAnnotation, drawArrow, drawCallout, drawCloud, drawLabel, drawNorthArrow, labelTip, leaderAttach } from './draw';
import { editAnnotationText, HEAD_OPTIONS } from './anno-entity';
import { closeInlineEditors, openTextEditor } from './inline';
import { annoSnap, drawSnapMarker, extraSnapSources, isRepeatPress, type AnnoSnap } from './snapping';
import { placeWithSpec } from './spec-flow';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import {
  KIND_OF_ENTITY,
  type Annotation,
  type ArrowNote,
  type ArrowStyle,
  type CalloutNote,
  type CalloutShape,
  type LabelNote,
  type MarkerNote,
  type NorthStyle,
  type NoteNote,
  type TextNote,
} from './types';

const PREVIEW = SELECT_COLOR;

function addAnno(app: App, a: Annotation): void {
  app.store.commit((d) => {
    (d.annotations ??= []).push(a);
  });
}

/** Grid-snapped point (no object snaps) for placing text. */
function gridPoint(app: App, p: Vec2): Vec2 {
  return app.editor.snap(p, { joints: false, walls: false, points: false }).point;
}

/** The annotation of the given entity types under a plan point, if any. */
function annotationAt(app: App, p: Vec2, types: string[]): EntityRef | null {
  const zoom = app.editor.zoom;
  const prims = app.editor.prims.filter((x) => x.ref && types.includes(x.ref.type));
  return hitTest(prims, p, 4 / zoom, zoom)?.ref ?? null;
}

/** Open the specification dialog of an existing annotation. */
function openExisting(app: App, ref: EntityRef): void {
  app.editor.setSelection([ref]);
  openSpecDialog(app, [ref]);
}

const ICONS = {
  text: '<svg viewBox="0 0 16 16"><path d="M3 3.5h10M8 3.5V13.5M5.5 13.5h5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>',
  rich: '<svg viewBox="0 0 16 16"><path d="M2 3h8M6 3v10" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M9 8h5M9 10.5h5M9 13h4" stroke="currentColor" stroke-width="1"/></svg>',
  callout:
    '<svg viewBox="0 0 16 16"><circle cx="10" cy="6" r="4.6" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M5.4 6h9.2" stroke="currentColor" stroke-width="0.9"/><path d="M6.6 9 2 14" stroke="currentColor" stroke-width="1.1"/></svg>',
  marker: '<svg viewBox="0 0 16 16"><circle cx="6" cy="9" r="4" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6 5v8M2 9h8" stroke="currentColor" stroke-width="0.9"/><path d="M6 5a4 4 0 0 1 4 4H6z" fill="currentColor"/><path d="M11 4h4" stroke="currentColor" stroke-width="1.2"/></svg>',
  note: '<svg viewBox="0 0 16 16"><path d="M3 8 5.5 3.5h5L13 8l-2.5 4.5h-5z" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 5.6v5" stroke="currentColor" stroke-width="1.4"/></svg>',
  schedule: '<svg viewBox="0 0 16 16"><rect x="1.5" y="2" width="13" height="12" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 5h13M1.5 8h13M1.5 11h13M5 5v9" stroke="currentColor" stroke-width="0.8"/></svg>',
  leader: '<svg viewBox="0 0 16 16"><path d="M2.5 13.5 7 8h7" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 14.8 2.4 11.6l1.7 1.4z" fill="currentColor"/><path d="M8.5 4.5h6M8.5 6.5h4" stroke="currentColor" stroke-width="1.1"/></svg>',
  label:
    '<svg viewBox="0 0 16 16"><path d="M2 4.5h7" stroke="currentColor" stroke-width="1.6"/><path d="M9.5 5.5h1.5L14 12" fill="none" stroke="currentColor" stroke-width="1.1"/><circle cx="14" cy="12.5" r="1.3" fill="currentColor"/></svg>',
  arrow: '<svg viewBox="0 0 16 16"><path d="M2 13.5 12 3.5" stroke="currentColor" stroke-width="1.4"/><path d="M14 1.8 12.9 7 9 3.1z" fill="currentColor"/></svg>',
  north:
    '<svg viewBox="0 0 16 16"><circle cx="8" cy="9" r="6" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M8 3.5 10.5 12 8 10.3z" fill="currentColor"/><path d="M8 3.5 5.5 12 8 10.3z" fill="none" stroke="currentColor" stroke-width="0.8"/></svg>',
  cloud:
    '<svg viewBox="0 0 16 16"><path d="M3 5a2 2 0 0 1 3.5-1.5A2 2 0 0 1 10 3.3a2 2 0 0 1 3.4 1.9 2 2 0 0 1 .5 3.5 2 2 0 0 1-2 3.2 2 2 0 0 1-3.4.6 2 2 0 0 1-3.5-.3A2 2 0 0 1 2.3 9 2 2 0 0 1 3 5z" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
};

/** The text defaults of the plan. */
function tdef(app: App): NonNullable<PlanData['settings']['textDefaults']> {
  return app.store.data.settings.textDefaults ?? { size: 6 };
}

/** A new text object with the default text style. */
function newText(app: App, at: Vec2, extra: Partial<TextNote> = {}): TextNote {
  const s = app.store.data.settings;
  const style = textStyleById(s, tdef(app).style);
  const t: TextNote = { kind: 'text', id: newId('an'), levelId: app.levelId, at: { ...at }, text: '', size: style.size, style: style.id, ...extra };
  const align = extra.align ?? tdef(app).align;
  if (align && align !== 'left') t.align = align;
  else delete t.align;
  return t;
}

const hasText = (id: string) => (d: PlanData): boolean => {
  const a = findAnno(d, id);
  if (!a) return false;
  if (a.kind === 'text' || a.kind === 'note') return !!a.text.trim();
  if (a.kind === 'callout') return !!(a.text.trim() || a.lower?.trim() || a.linkPage);
  return true;
};

// ---------------------------------------------------------------------------
// Text: click, then the Text Specification dialog.

registerTool({
  id: 'text',
  label: 'Text',
  group: 'text',
  menu: 'Annotate/Text',
  order: 100,
  icon: ICONS.text,
  cursor: 'text',
  description: 'Click where the upper left corner of the text goes; type it in the Text Specification dialog.',
  hint: () => 'Click where the text goes: the Text Specification dialog opens. Click existing text to open it.',
  deactivate: () => closeInlineEditors(true),
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['text']);
    if (hit) {
      openExisting(app, hit);
      return;
    }
    const t = newText(app, gridPoint(app, e.p));
    placeWithSpec(app, { type: 'text', id: t.id }, (d) => (d.annotations ??= []).push(t), hasText(t.id));
  },
});

// ---------------------------------------------------------------------------
// Rich Text: drag a box and type in place with the Edit Bar.

const rich = { start: null as Vec2 | null, mouse: null as Vec2 | null, press: null as Vec2 | null };

function startRichEditor(app: App, at: Vec2, width: number | undefined, leader?: { pts: Vec2[]; head: ArrowStyle }, align?: TextNote['align']): void {
  const s = app.store.data.settings;
  const style = textStyleById(s, tdef(app).style);
  const levelId = app.levelId;
  openTextEditor(app, {
    at,
    size: style.size,
    text: '',
    align: align ?? tdef(app).align ?? 'left',
    bold: style.bold,
    italic: style.italic,
    underline: style.underline,
    color: style.color,
    width,
    bar: { styles: textStylesOf(s), style: style.id },
    placeholder: 'Type text…',
    commit(text, fmt) {
      if (!text.trim()) return;
      const st = textStyleById(app.store.data.settings, fmt.style ?? style.id);
      const t: TextNote = { kind: 'text', id: newId('an'), levelId, at, text, size: fmt.size, style: st.id, rich: true };
      if (width) t.width = Math.round(width);
      if (!!fmt.bold !== !!st.bold) t.bold = !!fmt.bold;
      if (!!fmt.italic !== !!st.italic) t.italic = !!fmt.italic;
      if (!!fmt.underline !== !!st.underline) t.underline = !!fmt.underline;
      if (fmt.color && fmt.color !== (st.color ?? '#22211e')) t.color = fmt.color;
      if (fmt.align && fmt.align !== 'left') t.align = fmt.align;
      if (leader) t.leaders = [{ pts: leader.pts.map((p) => ({ ...p })), head: leader.head }];
      addAnno(app, t);
    },
  });
}

registerTool({
  id: 'rich-text',
  label: 'Rich Text',
  group: 'text',
  menu: 'Annotate/Text',
  order: 101,
  icon: ICONS.rich,
  cursor: 'text',
  description: 'Drag a box and type in it, with the Edit Bar for bold, italic, underline, style and alignment.',
  hint: () => (rich.start ? 'Release to make the text box, then type. Click outside the box when done.' : 'Drag a box for the text and type in it; a click opens the Rich Text Specification dialog.'),
  deactivate() {
    rich.start = null;
    closeInlineEditors(true);
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['text']);
    if (hit && annoOfKind(app.store.data, hit.id, 'text')?.rich) {
      editAnnotationText(app, hit.id);
      return;
    }
    rich.start = gridPoint(app, e.p);
    rich.press = { ...e.screen };
  },
  pointerMove(app, e) {
    rich.mouse = gridPoint(app, e.p);
  },
  pointerUp(app, e) {
    const start = rich.start;
    const press = rich.press;
    rich.start = null;
    rich.press = null;
    if (!start || !press || e.button !== 0) return;
    const end = gridPoint(app, e.p);
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6 || Math.abs(end.x - start.x) < 2) {
      const t = newText(app, start, { rich: true, width: tdef(app).richWidth ?? 96 });
      placeWithSpec(app, { type: 'text', id: t.id }, (d) => (d.annotations ??= []).push(t), hasText(t.id));
      return;
    }
    const at = { x: Math.min(start.x, end.x), y: Math.min(start.y, end.y) };
    startRichEditor(app, at, Math.abs(end.x - start.x));
  },
  overlay(_app, d) {
    if (!rich.start || !rich.mouse) return;
    d.polygon(rectCorners(rich.start, rich.mouse), { stroke: { color: PREVIEW, width: 1, dash: [4, 3] } });
  },
});

// ---------------------------------------------------------------------------
// Leader Line: from the arrow tip to a bend, then click where the text goes.

const leader = { pts: [] as Vec2[], mouse: null as AnnoSnap | null, press: null as Vec2 | null };

function finishLeader(app: App, textAt: Vec2): void {
  const pts = leader.pts;
  leader.pts = [];
  // Drawn left to right: the text starts at the click; right to left: it ends there; vertical: centred.
  const tip = pts[0];
  const dx = textAt.x - tip.x;
  const dy = textAt.y - tip.y;
  const align: TextNote['align'] = Math.abs(dx) < Math.abs(dy) * 0.3 ? 'center' : dx >= 0 ? 'left' : 'right';
  const head = tdef(app).arrow ?? 'arrow';
  const size = textSizeDefault(app.store.data.settings);
  // The leader runs text -> bends -> tip; the text's first line is centred on the click.
  const lp = [...pts.slice(1).reverse(), tip].filter((p) => dist(p, textAt) > 0.5);
  startRichEditor(app, { x: textAt.x, y: textAt.y - size * 0.6 }, undefined, lp.length ? { pts: lp, head } : undefined, align);
}

registerTool({
  id: 'leader-line',
  label: 'Leader Line',
  group: 'text',
  menu: 'Annotate/Text',
  order: 104,
  icon: ICONS.leader,
  description: 'Drag from the point the arrow points at to a bend, then click where the text goes and type.',
  hint: () =>
    !leader.pts.length
      ? 'Drag from the point the arrow points at to where the leader bends (click twice in one spot for text without a leader).'
      : 'Click where the text goes (or click more bends; click the same spot twice to stop).',
  deactivate() {
    leader.pts = [];
    closeInlineEditors(true);
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      leader.pts = [];
      return;
    }
    const last = leader.pts[leader.pts.length - 1];
    const s = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
    if (!leader.pts.length) {
      leader.pts = [s.point];
      leader.press = { ...e.screen };
      return;
    }
    const p = last && dist(s.point, last) < 6 / Math.max(app.editor.zoom, 0.05) ? last : s.point;
    finishLeader(app, p);
  },
  pointerMove(app, e) {
    const last = leader.pts[leader.pts.length - 1];
    leader.mouse = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
  },
  pointerUp(app, e) {
    const press = leader.press;
    leader.press = null;
    if (!press || leader.pts.length !== 1 || e.button !== 0) return;
    if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= 6) return;
    // Releasing a drag sets the bend.
    leader.pts.push(annoSnap(app, e.p, { from: leader.pts[0], free: e.shift }).point);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && leader.pts.length) {
      leader.pts = [];
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const m = leader.mouse;
    if (leader.pts.length && m) {
      const pts = [...leader.pts, m.point];
      const size = textSizeDefault(app.store.data.settings);
      drawArrow(d, { kind: 'arrow', id: 'preview', levelId: app.levelId, pts: [...pts].reverse(), head: tdef(app).arrow ?? 'arrow', color: PREVIEW, size: size * 1.25 });
    }
    drawSnapMarker(app, d, m);
  },
});

// ---------------------------------------------------------------------------
// Callout: click (or drag from the point it refers to); its dialog opens.

const callout = { press: null as { p: Vec2; snap: AnnoSnap; screen: Vec2 } | null, mouse: null as Vec2 | null };

function newCallout(app: App, at: Vec2, tip: Vec2): CalloutNote {
  const t = tdef(app);
  return { kind: 'callout', id: newId('an'), levelId: app.levelId, at, tip, text: '', size: textSizeDefault(app.store.data.settings), shape: t.calloutShape ?? 'circle' };
}

registerTool({
  id: 'callout',
  label: 'Callout',
  group: 'text',
  menu: 'Annotate/Text',
  order: 102,
  icon: ICONS.callout,
  description: 'Click to place a callout (drag from what it points at for a leader); its Callout Specification dialog opens.',
  hint: () => (callout.press ? 'Release where the callout goes.' : 'Click where the callout goes, or drag from the point it refers to.'),
  deactivate() {
    callout.press = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['callout']);
    if (hit) {
      openExisting(app, hit);
      return;
    }
    callout.press = { p: e.p, snap: annoSnap(app, e.p), screen: { ...e.screen } };
  },
  pointerMove(_app, e) {
    callout.mouse = e.p;
  },
  pointerUp(app, e) {
    const press = callout.press;
    callout.press = null;
    if (!press || e.button !== 0) return;
    const dragged = Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) > 6;
    const at = dragged ? gridPoint(app, e.p) : gridPoint(app, press.p);
    const c = newCallout(app, at, dragged ? press.snap.point : at);
    placeWithSpec(app, { type: 'callout', id: c.id }, (d) => (d.annotations ??= []).push(c), hasText(c.id));
  },
  overlay(app, d) {
    const m = callout.mouse;
    if (!m) return;
    const tip = callout.press ? callout.press.snap.point : m;
    drawCallout(d, { ...newCallout(app, m, tip), text: '1', lower: 'A-1' }, PREVIEW);
  },
});

// ---------------------------------------------------------------------------
// Marker: click; the Marker Specification dialog opens.

registerTool({
  id: 'marker',
  label: 'Marker',
  group: 'text',
  menu: 'Annotate/Text',
  order: 103,
  icon: ICONS.marker,
  description: 'Click to place a Point Marker, Test Boring or Level Line; its Marker Specification dialog opens.',
  hint: () => 'Click where the marker goes: the Marker Specification dialog opens.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['marker']);
    if (hit) {
      openExisting(app, hit);
      return;
    }
    const s = annoSnap(app, e.p);
    const m: MarkerNote = { kind: 'marker', id: newId('an'), levelId: app.levelId, at: s.point, style: tdef(app).markerStyle ?? 'point', size: 12 };
    placeWithSpec(app, { type: 'marker', id: m.id }, (d) => (d.annotations ??= []).push(m), () => true);
  },
  pointerMove(app, e) {
    markerHover = annoSnap(app, e.p);
  },
  overlay(app, d) {
    drawSnapMarker(app, d, markerHover);
  },
});
let markerHover: AnnoSnap | null = null;

// Markers are snap targets for dimensions and CAD (Chief: Point Markers).
extraSnapSources.push((levelId) => {
  try {
    return (getApp().store.data.annotations ?? []).flatMap((a) => (a.kind === 'marker' && a.levelId === levelId ? [a.at] : []));
  } catch {
    return [];
  }
});

// CAD > Points > Point Marker: click to place a permanent point marker (a cross to snap and dimension to).
registerTool({
  id: 'cad-point-marker',
  label: 'Point Marker',
  group: 'cad',
  menu: 'Annotate/CAD',
  order: 195,
  icon: ICONS.marker,
  description: 'Click to place a permanent point marker that dimensions and other objects can snap to.',
  hint: () => 'Click to place a point marker. Open it to add a label or change its type.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const s = annoSnap(app, e.p);
    addAnno(app, { kind: 'marker', id: newId('an'), levelId: app.levelId, at: s.point, style: 'point', size: 8 });
  },
  pointerMove(app, e) {
    markerHover = annoSnap(app, e.p);
  },
  overlay(app, d) {
    drawSnapMarker(app, d, markerHover);
  },
});

// ---------------------------------------------------------------------------
// Note: click (or drag from a tip); the Note Specification dialog opens.

const noteState = { press: null as { p: Vec2; snap: AnnoSnap; screen: Vec2 } | null, mouse: null as Vec2 | null };

registerTool({
  id: 'note',
  label: 'Note',
  group: 'text',
  menu: 'Annotate/Text',
  order: 106,
  icon: ICONS.note,
  description: 'Click to place a numbered note (drag from a tip for a leader); its text is listed in the Note Schedule.',
  hint: () => (noteState.press ? 'Release where the note symbol goes.' : 'Click where the note goes, or drag from the point it refers to. Its text goes in the Note Schedule.'),
  deactivate() {
    noteState.press = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['note']);
    if (hit) {
      openExisting(app, hit);
      return;
    }
    noteState.press = { p: e.p, snap: annoSnap(app, e.p), screen: { ...e.screen } };
  },
  pointerMove(_app, e) {
    noteState.mouse = e.p;
  },
  pointerUp(app, e) {
    const press = noteState.press;
    noteState.press = null;
    if (!press || e.button !== 0) return;
    const dragged = Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) > 6;
    const at = dragged ? gridPoint(app, e.p) : gridPoint(app, press.p);
    const n: NoteNote = {
      kind: 'note',
      id: newId('an'),
      levelId: app.levelId,
      at,
      tip: dragged ? press.snap.point : at,
      text: '',
      size: textSizeDefault(app.store.data.settings),
      type: noteTypesOf(app.store.data.settings)[0].id,
    };
    placeWithSpec(app, { type: 'note', id: n.id }, (d) => (d.annotations ??= []).push(n), hasText(n.id));
  },
  overlay(app, d) {
    const m = noteState.mouse;
    if (!m) return;
    const tip = noteState.press ? noteState.press.snap.point : m;
    const n: NoteNote = { kind: 'note', id: 'preview', levelId: app.levelId, at: m, tip, text: '', size: textSizeDefault(app.store.data.settings), type: noteTypesOf(app.store.data.settings)[0].id };
    drawAnnotation(app, d, n, PREVIEW, new Map([['preview', (app.store.data.annotations?.filter((a) => a.kind === 'note').length ?? 0) + 1]]));
  },
});

// ---------------------------------------------------------------------------
// Note Schedule (Tools > Schedules > Note Schedule): click to place the table.

let scheduleHover: Vec2 | null = null;

export function placeNoteSchedule(app: App, at: Vec2): string {
  const id = newId('an');
  addAnno(app, { kind: 'note-schedule', id, levelId: app.levelId, at, size: textSizeDefault(app.store.data.settings), title: 'Notes' });
  return id;
}

registerTool({
  id: 'note-schedule',
  label: 'Note Schedule',
  group: 'text',
  menu: 'Annotate/Text',
  order: 107,
  icon: ICONS.schedule,
  description: 'Click to place a schedule that lists the notes and their numbers.',
  hint: () => 'Click where the upper left corner of the Note Schedule goes.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const id = placeNoteSchedule(app, gridPoint(app, e.p));
    app.setTool('select');
    app.editor.setSelection([{ type: 'note-schedule', id }]);
  },
  pointerMove(app, e) {
    scheduleHover = gridPoint(app, e.p);
  },
  overlay(app, d) {
    if (!scheduleHover) return;
    drawAnnotation(app, d, { kind: 'note-schedule', id: 'preview', levelId: app.levelId, at: scheduleHover, size: textSizeDefault(app.store.data.settings), title: 'Notes' }, PREVIEW);
  },
});

// ---------------------------------------------------------------------------
// Label (OURS): click something, then where its label goes.

const labelState = { target: null as EntityRef | null, hover: null as EntityRef | null, mouse: null as Vec2 | null };

function targetAt(app: App, p: Vec2): EntityRef | null {
  const zoom = app.editor.zoom;
  const prims = app.editor.prims.filter((x) => x.ref && !KIND_OF_ENTITY[x.ref.type] && x.ref.type !== 'dimension' && x.ref.type !== 'cad');
  return hitTest(prims, p, 4 / zoom, zoom)?.ref ?? null;
}

function previewLabel(app: App, target: EntityRef, at: Vec2): LabelNote {
  const l: LabelNote = { kind: 'label', id: 'preview', levelId: app.levelId, target, at, tip: at, size: textSizeDefault(app.store.data.settings) };
  l.tip = labelTip(app, l);
  return l;
}

registerTool({
  id: 'label',
  label: 'Label',
  group: 'text',
  menu: 'Annotate/Text',
  order: 108,
  icon: ICONS.label,
  description: 'Label a wall, door, window, object or room with its name or size code.',
  hint: () => (labelState.target ? 'Click where the label goes.' : 'Click a wall, door, window, object or room to label it with its name.'),
  deactivate() {
    labelState.target = null;
    labelState.hover = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      labelState.target = null;
      return;
    }
    if (!labelState.target) {
      const t = targetAt(app, e.p);
      if (!t) {
        app.ui.toast('Click on something to label.');
        return;
      }
      labelState.target = t;
      return;
    }
    const l = previewLabel(app, labelState.target, gridPoint(app, e.p));
    addAnno(app, { ...l, id: newId('an') });
    labelState.target = null;
  },
  pointerMove(app, e) {
    labelState.mouse = e.p;
    labelState.hover = labelState.target ? null : targetAt(app, e.p);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && labelState.target) {
      labelState.target = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const m = labelState.mouse;
    if (labelState.target && m) {
      drawLabel(app, d, { ...previewLabel(app, labelState.target, m), color: PREVIEW });
      return;
    }
    if (labelState.hover && m) {
      const tip = labelTip(app, previewLabel(app, labelState.hover, m));
      const px = 1 / Math.max(app.editor.zoom, 0.05);
      d.circle(tip, 6 * px, { stroke: { color: PREVIEW, width: 1.5 } });
    }
  },
});

// ---------------------------------------------------------------------------
// Text Line with Arrow: click points; double-click, Enter or right-click
// finishes. Started on a text object, the arrow is attached to that text.

const arrowState = { pts: [] as Vec2[], hover: null as AnnoSnap | null, attach: null as string | null };

function finishArrow(app: App): void {
  const pts = arrowState.pts.filter((p, i, all) => i === 0 || dist(p, all[i - 1]) > 0.5);
  const attach = arrowState.attach;
  arrowState.pts = [];
  arrowState.attach = null;
  const head = tdef(app).arrow ?? 'arrow';
  if (attach) {
    // Attached: the leader runs from the text through the clicked points.
    const lp = pts.slice(1);
    if (!lp.length) return;
    app.store.commit((d) => {
      const t = annoOfKind(d, attach, 'text');
      if (t) (t.leaders ??= []).push({ pts: lp, head });
    });
    return;
  }
  if (pts.length < 2) return;
  const a: ArrowNote = { kind: 'arrow', id: newId('an'), levelId: app.levelId, pts, head, size: Math.max(6, textSizeDefault(app.store.data.settings) * 1.4) };
  addAnno(app, a);
}

registerTool({
  id: 'arrow',
  label: 'Text Line with Arrow',
  group: 'text',
  menu: 'Annotate/Text',
  order: 105,
  icon: ICONS.arrow,
  description: 'Click points of a line with an arrow at its end; start on a text object to attach it to the text.',
  hint: () =>
    arrowState.pts.length
      ? 'Click more points; double-click, Enter or right-click puts the arrowhead on the last point. Shift: 45°/90° only; Ctrl: any angle.'
      : 'Click where the arrow starts (on a text object to attach it).',
  deactivate(app) {
    finishArrow(app);
  },
  pointerDown(app, e) {
    if (e.button === 2) {
      finishArrow(app);
      return;
    }
    if (e.button !== 0 || isRepeatPress(e)) return;
    const last = arrowState.pts[arrowState.pts.length - 1];
    if (!last) {
      const hit = annotationAt(app, e.p, ['text']);
      if (hit) {
        const t = annoOfKind(app.store.data, hit.id, 'text');
        if (t) {
          arrowState.attach = hit.id;
          arrowState.pts.push(leaderAttach(app.store.data.settings, t, e.p));
          return;
        }
      }
    }
    const s = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
    if (last && dist(last, s.point) < 0.5) return;
    arrowState.pts.push(s.point);
  },
  pointerMove(app, e) {
    const last = arrowState.pts[arrowState.pts.length - 1];
    arrowState.hover = annoSnap(app, e.p, { from: last ?? null, free: e.shift });
  },
  doubleClick: (app) => finishArrow(app),
  keyDown(app, e) {
    if (e.key === 'Enter' && arrowState.pts.length) {
      finishArrow(app);
      return true;
    }
    if (e.key === 'Escape' && arrowState.pts.length) {
      arrowState.pts = [];
      arrowState.attach = null;
      return true;
    }
    if (e.key === 'Backspace' && arrowState.pts.length) {
      arrowState.pts.pop();
      if (!arrowState.pts.length) arrowState.attach = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const h = arrowState.hover;
    const pts = h ? [...arrowState.pts, h.point] : arrowState.pts;
    if (pts.length >= 2) drawArrow(d, { kind: 'arrow', id: 'preview', levelId: app.levelId, pts, head: tdef(app).arrow ?? 'arrow', color: PREVIEW, size: Math.max(6, textSizeDefault(app.store.data.settings) * 1.4) });
    drawSnapMarker(app, d, h);
  },
});

// ---------------------------------------------------------------------------
// North Pointer: click to place it, move to point it at north, click to set.

const northSettings = { style: 'classic' as NorthStyle, size: 48 };
const northState = { at: null as Vec2 | null, mouse: null as Vec2 | null };

function northFrom(at: Vec2, m: Vec2, shift: boolean): number {
  let deg = (Math.atan2(m.x - at.x, -(m.y - at.y)) * 180) / Math.PI;
  deg = shift ? Math.round(deg) : Math.round(deg / 5) * 5;
  return ((deg % 360) + 360) % 360;
}

let northShift = false;

registerTool({
  id: 'north-arrow',
  label: 'North Pointer',
  group: 'text',
  menu: 'Annotate/Text',
  order: 110,
  icon: ICONS.north,
  description: 'Place the north pointer and turn it to true north (used by sun studies).',
  hint: (app) =>
    northState.at
      ? `Point at true north and click (5° steps; Shift = 1°). Currently ${formatAngle(northState.mouse ? northFrom(northState.at, northState.mouse, northShift) : app.store.data.settings.northAngle ?? 0)}. Esc keeps the current north.`
      : "Click where the north pointer goes. Then point it at true north (sets the plan's north for sun studies).",
  deactivate() {
    northState.at = null;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    if (!northState.at) {
      northState.at = gridPoint(app, e.p);
      return;
    }
    const at = northState.at;
    northState.at = null;
    const angle = dist(at, e.p) > 6 / Math.max(app.editor.zoom, 0.05) ? northFrom(at, e.p, e.shift) : app.store.data.settings.northAngle ?? 0;
    placeNorth(app, at, angle);
  },
  pointerMove(_app, e) {
    northState.mouse = e.p;
    northShift = e.shift;
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && northState.at) {
      placeNorth(app, northState.at, app.store.data.settings.northAngle ?? 0);
      northState.at = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const at = northState.at ?? northState.mouse;
    if (!at) return;
    const angle = northState.at && northState.mouse && dist(northState.at, northState.mouse) > 1 ? northFrom(northState.at, northState.mouse, northShift) : app.store.data.settings.northAngle ?? 0;
    drawNorthArrow(d, { kind: 'north', id: 'preview', levelId: app.levelId, at, size: northSettings.size, style: northSettings.style, color: PREVIEW }, angle);
    if (northState.at && northState.mouse) d.line(northState.at, northState.mouse, { color: PREVIEW, width: 1, dash: [4, 3] });
  },
  idleProps: () => [
    {
      title: 'North Pointer',
      fields: [
        {
          kind: 'select',
          label: 'Style',
          value: northSettings.style,
          options: [
            { value: 'classic', label: 'Classic (circle)' },
            { value: 'compass', label: 'Compass rose' },
            { value: 'simple', label: 'Simple arrow' },
          ],
          set: (v) => (northSettings.style = v as NorthStyle),
        },
        { kind: 'length', label: 'Size', value: northSettings.size, min: 6, max: 600, set: (v) => (northSettings.size = v) },
        hintField('A plan has one north pointer; placing another moves it.'),
      ],
    },
  ],
});

function placeNorth(app: App, at: Vec2, angle: number): void {
  app.store.commit((d) => {
    d.settings.northAngle = angle;
    const list = (d.annotations ??= []);
    const existing = list.find((a) => a.kind === 'north');
    if (existing && existing.kind === 'north') {
      existing.at = at;
      existing.style = northSettings.style;
      existing.size = northSettings.size;
    } else {
      list.push({ kind: 'north', id: newId('an'), levelId: app.levelId, at, size: northSettings.size, style: northSettings.style });
    }
  });
  app.ui.toast(`North set to ${formatAngle(angle)} (clockwise from the top of the plan).`, 'success');
}

// ---------------------------------------------------------------------------
// Revision cloud: drag a rectangle, or click corners and double-click/Enter.

const cloudSettings = { arc: 15 };
const cloudState = { pts: [] as Vec2[], start: null as Vec2 | null, dragging: false, mouse: null as Vec2 | null };

function addCloud(app: App, pts: Vec2[]): void {
  if (pts.length < 3) return;
  addAnno(app, { kind: 'cloud', id: newId('an'), levelId: app.levelId, pts, arc: cloudSettings.arc });
}

function finishCloud(app: App): void {
  const pts = cloudState.pts;
  cloudState.pts = [];
  addCloud(app, pts);
}

registerTool({
  id: 'revision-cloud',
  label: 'Revision Cloud',
  group: 'text',
  menu: 'Annotate/Text',
  order: 111,
  icon: ICONS.cloud,
  description: 'Drag a rectangle (or click corners) to draw a revision cloud around changes.',
  hint: () =>
    cloudState.pts.length ? 'Click more corners; double-click, Enter or click the first corner to close the cloud.' : 'Drag a rectangle to cloud an area, or click corners of a shape.',
  deactivate(app) {
    finishCloud(app);
    cloudState.start = null;
  },
  pointerDown(app, e) {
    if (e.button === 2) {
      finishCloud(app);
      return;
    }
    if (e.button !== 0 || isRepeatPress(e)) return;
    const p = gridPoint(app, e.p);
    if (cloudState.pts.length) {
      if (cloudState.pts.length >= 3 && dist(p, cloudState.pts[0]) < 8 / Math.max(app.editor.zoom, 0.05)) {
        finishCloud(app);
        return;
      }
      cloudState.pts.push(p);
      return;
    }
    cloudState.start = p;
    cloudState.dragging = true;
  },
  pointerMove(_app, e) {
    cloudState.mouse = e.p;
  },
  pointerUp(app, e) {
    if (!cloudState.dragging || !cloudState.start) return;
    cloudState.dragging = false;
    const start = cloudState.start;
    cloudState.start = null;
    const p = gridPoint(app, e.p);
    if (Math.abs(p.x - start.x) > 6 && Math.abs(p.y - start.y) > 6) addCloud(app, rectCorners(start, p));
    else cloudState.pts = [start];
  },
  doubleClick: (app) => finishCloud(app),
  keyDown(app, e) {
    if (e.key === 'Enter' && cloudState.pts.length) {
      finishCloud(app);
      return true;
    }
    if (e.key === 'Escape' && (cloudState.pts.length || cloudState.start)) {
      cloudState.pts = [];
      cloudState.start = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const m = cloudState.mouse;
    if (!m) return;
    let pts: Vec2[] | null = null;
    if (cloudState.dragging && cloudState.start) pts = rectCorners(cloudState.start, gridPoint(app, m));
    else if (cloudState.pts.length) pts = [...cloudState.pts, gridPoint(app, m)];
    if (pts && pts.length >= 2) {
      if (pts.length >= 3) drawCloud(d, { kind: 'cloud', id: 'preview', levelId: app.levelId, pts, arc: cloudSettings.arc, color: PREVIEW });
      else d.line(pts[0], pts[1], { color: PREVIEW, dash: [4, 3] });
    }
  },
  idleProps: (): PropSection[] => [
    {
      title: 'New revision clouds',
      fields: [{ kind: 'length', label: 'Arc length', value: cloudSettings.arc, min: 2, max: 240, set: (v) => (cloudSettings.arc = v) }],
    },
  ],
});

export { HEAD_OPTIONS };
export type { CalloutShape };
