// Annotation tools (toolbar group "Text", menu Annotate > Text): Text (T),
// Callout, Label, Arrow, North Arrow and Revision Cloud.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { dist, type Vec2 } from '../../core/geometry';
import { newId } from '../../core/model';
import { registerTool, type Field, type PropSection } from '../../core/registry';
import { hitTest, SELECT_COLOR } from '../../core/render2d';
import { formatAngle, formatLength } from '../../core/units';
import { rectCorners } from '../cad-tools/geom';
import { hintField, textSizeDefault } from './data';
import { drawArrow, drawCallout, drawCloud, drawLabel, drawNorthArrow, labelTip } from './draw';
import { editAnnotationText, HEAD_OPTIONS } from './anno-entity';
import { closeInlineEditors, openTextEditor } from './inline';
import { annoSnap, drawSnapMarker, isRepeatPress, type AnnoSnap } from './snapping';
import { KIND_OF_ENTITY, TEXT_SIZES, type Annotation, type ArrowNote, type ArrowStyle, type CalloutShape, type LabelNote, type NorthStyle } from './types';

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

const ICONS = {
  text: '<svg viewBox="0 0 16 16"><path d="M3 3.5h10M8 3.5V13.5M5.5 13.5h5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>',
  callout:
    '<svg viewBox="0 0 16 16"><rect x="6" y="1.5" width="8.5" height="6" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M6.5 6.5 2 13" stroke="currentColor" stroke-width="1.1"/><path d="M1.2 14.3 2.1 11l1.6 1.2z" fill="currentColor"/></svg>',
  label:
    '<svg viewBox="0 0 16 16"><path d="M2 4.5h7" stroke="currentColor" stroke-width="1.6"/><path d="M9.5 5.5h1.5L14 12" fill="none" stroke="currentColor" stroke-width="1.1"/><circle cx="14" cy="12.5" r="1.3" fill="currentColor"/></svg>',
  arrow: '<svg viewBox="0 0 16 16"><path d="M2 13.5 12 3.5" stroke="currentColor" stroke-width="1.4"/><path d="M14 1.8 12.9 7 9 3.1z" fill="currentColor"/></svg>',
  north:
    '<svg viewBox="0 0 16 16"><circle cx="8" cy="9" r="6" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M8 3.5 10.5 12 8 10.3z" fill="currentColor"/><path d="M8 3.5 5.5 12 8 10.3z" fill="none" stroke="currentColor" stroke-width="0.8"/></svg>',
  cloud:
    '<svg viewBox="0 0 16 16"><path d="M3 5a2 2 0 0 1 3.5-1.5A2 2 0 0 1 10 3.3a2 2 0 0 1 3.4 1.9 2 2 0 0 1 .5 3.5 2 2 0 0 1-2 3.2 2 2 0 0 1-3.4.6 2 2 0 0 1-3.5-.3A2 2 0 0 1 2.3 9 2 2 0 0 1 3 5z" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
};

// ---------------------------------------------------------------------------
// Text (T)

const textSettings = {
  size: null as number | null,
  bold: false,
  italic: false,
  align: 'left' as 'left' | 'center' | 'right',
  color: '#22211e',
};

function sizeSelect(value: number, set: (v: number) => void): Field {
  const options = TEXT_SIZES.map((t) => ({ value: String(t.value), label: `${t.label} (${formatLength(t.value)})` }));
  if (!TEXT_SIZES.some((t) => t.value === value)) options.push({ value: String(value), label: formatLength(value) });
  return { kind: 'select', label: 'Size', value: String(value), options, set: (v) => set(Number(v)) };
}

registerTool({
  id: 'text',
  label: 'Text',
  group: 'text',
  menu: 'Annotate/Text',
  key: 't',
  order: 100,
  icon: ICONS.text,
  cursor: 'text',
  hint: () => 'Click to place text and type. Enter finishes, Shift+Enter adds a line, Esc cancels. Click existing text to edit it.',
  deactivate: () => closeInlineEditors(true),
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = annotationAt(app, e.p, ['text', 'callout', 'label']);
    if (hit) {
      editAnnotationText(app, hit.id);
      return;
    }
    const at = gridPoint(app, e.p);
    const size = textSettings.size ?? textSizeDefault(app.store.data.settings);
    const levelId = app.levelId;
    openTextEditor(app, {
      at,
      size,
      text: '',
      align: textSettings.align,
      bold: textSettings.bold,
      italic: textSettings.italic,
      color: textSettings.color,
      commit(text) {
        if (!text.trim()) return;
        addAnno(app, {
          kind: 'text',
          id: newId('an'),
          levelId,
          at,
          text,
          size,
          ...(textSettings.bold ? { bold: true } : {}),
          ...(textSettings.italic ? { italic: true } : {}),
          ...(textSettings.align !== 'left' ? { align: textSettings.align } : {}),
          ...(textSettings.color !== '#22211e' ? { color: textSettings.color } : {}),
        });
      },
    });
  },
  idleProps(app): PropSection[] {
    const size = textSettings.size ?? textSizeDefault(app.store.data.settings);
    return [
      {
        title: 'New text',
        fields: [
          sizeSelect(size, (v) => (textSettings.size = v)),
          { kind: 'checkbox', label: 'Bold', value: textSettings.bold, set: (v) => (textSettings.bold = v) },
          { kind: 'checkbox', label: 'Italic', value: textSettings.italic, set: (v) => (textSettings.italic = v) },
          {
            kind: 'select',
            label: 'Alignment',
            value: textSettings.align,
            options: [
              { value: 'left', label: 'Left' },
              { value: 'center', label: 'Center' },
              { value: 'right', label: 'Right' },
            ],
            set: (v) => (textSettings.align = v as typeof textSettings.align),
          },
          { kind: 'color', label: 'Colour', value: textSettings.color, set: (v) => (textSettings.color = v) },
        ],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Callout: click the point it refers to, then where the box goes, then type.

const calloutSettings = { shape: 'bubble' as CalloutShape, arrow: 'arrow' as ArrowStyle };
const callout = { tip: null as AnnoSnap | null, mouse: null as Vec2 | null };

registerTool({
  id: 'callout',
  label: 'Callout',
  group: 'text',
  menu: 'Annotate/Text',
  order: 101,
  icon: ICONS.callout,
  hint: () => (callout.tip ? 'Click where the callout box goes, then type its text.' : 'Click the point the callout refers to.'),
  deactivate() {
    callout.tip = null;
    closeInlineEditors(true);
  },
  pointerDown(app, e) {
    if (e.button !== 0) {
      callout.tip = null;
      return;
    }
    if (!callout.tip) {
      callout.tip = annoSnap(app, e.p);
      return;
    }
    const tip = callout.tip.point;
    const at = gridPoint(app, e.p);
    callout.tip = null;
    const size = textSizeDefault(app.store.data.settings);
    const levelId = app.levelId;
    openTextEditor(app, {
      at,
      size,
      text: '',
      align: 'center',
      baseline: 'middle',
      placeholder: 'Callout text…',
      commit(text) {
        if (!text.trim()) return;
        addAnno(app, { kind: 'callout', id: newId('an'), levelId, at, tip, text, size, shape: calloutSettings.shape, ...(calloutSettings.arrow !== 'arrow' ? { arrow: calloutSettings.arrow } : {}) });
      },
    });
  },
  pointerMove(_app, e) {
    callout.mouse = e.p;
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && callout.tip) {
      callout.tip = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (!callout.tip || !callout.mouse) {
      if (callout.mouse) drawSnapMarker(app, d, annoSnap(app, callout.mouse));
      return;
    }
    const size = textSizeDefault(app.store.data.settings);
    drawCallout(d, { kind: 'callout', id: 'preview', levelId: app.levelId, at: callout.mouse, tip: callout.tip.point, text: 'Text', size, shape: calloutSettings.shape, color: PREVIEW, arrow: calloutSettings.arrow });
  },
  idleProps: () => [
    {
      title: 'New callouts',
      fields: [
        {
          kind: 'select',
          label: 'Shape',
          value: calloutSettings.shape,
          options: [
            { value: 'bubble', label: 'Rounded bubble' },
            { value: 'box', label: 'Box' },
            { value: 'circle', label: 'Circle' },
            { value: 'hexagon', label: 'Hexagon' },
          ],
          set: (v) => (calloutSettings.shape = v as CalloutShape),
        },
        { kind: 'select', label: 'Leader end', value: calloutSettings.arrow, options: HEAD_OPTIONS, set: (v) => (calloutSettings.arrow = v as ArrowStyle) },
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// Label: click something, then where its label goes.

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
  order: 102,
  icon: ICONS.label,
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
// Arrow: click points; double-click, Enter or right-click finishes.

const arrowSettings = { head: 'arrow' as ArrowStyle, curved: false, weight: 1 };
const arrowState = { pts: [] as Vec2[], hover: null as AnnoSnap | null };

function finishArrow(app: App): void {
  const pts = arrowState.pts.filter((p, i, all) => i === 0 || dist(p, all[i - 1]) > 0.5);
  arrowState.pts = [];
  if (pts.length < 2) return;
  const a: ArrowNote = { kind: 'arrow', id: newId('an'), levelId: app.levelId, pts, head: arrowSettings.head, size: Math.max(6, textSizeDefault(app.store.data.settings) * 1.4) };
  if (arrowSettings.curved && pts.length > 2) a.curved = true;
  if (arrowSettings.weight !== 1) a.weight = arrowSettings.weight;
  addAnno(app, a);
}

registerTool({
  id: 'arrow',
  label: 'Arrow',
  group: 'text',
  menu: 'Annotate/Text',
  order: 103,
  icon: ICONS.arrow,
  hint: () => (arrowState.pts.length ? 'Click more points; double-click, Enter or right-click puts the arrowhead on the last point. Shift: 45°/90° only; Ctrl: any angle.' : 'Click where the arrow starts.'),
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
      return true;
    }
    if (e.key === 'Backspace' && arrowState.pts.length) {
      arrowState.pts.pop();
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const h = arrowState.hover;
    const pts = h ? [...arrowState.pts, h.point] : arrowState.pts;
    if (pts.length >= 2) drawArrow(d, { kind: 'arrow', id: 'preview', levelId: app.levelId, pts, head: arrowSettings.head, curved: arrowSettings.curved, color: PREVIEW, size: Math.max(6, textSizeDefault(app.store.data.settings) * 1.4) });
    drawSnapMarker(app, d, h);
  },
  idleProps: () => [
    {
      title: 'New arrows',
      fields: [
        { kind: 'select', label: 'Head', value: arrowSettings.head, options: HEAD_OPTIONS, set: (v) => (arrowSettings.head = v as ArrowStyle) },
        { kind: 'checkbox', label: 'Curved', value: arrowSettings.curved, set: (v) => (arrowSettings.curved = v) },
        { kind: 'number', label: 'Line weight', value: arrowSettings.weight, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => (arrowSettings.weight = v) },
      ],
    },
  ],
});

// ---------------------------------------------------------------------------
// North arrow: click to place it, move to point it at north, click to set.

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
  label: 'North Arrow',
  group: 'text',
  menu: 'Annotate/Text',
  order: 104,
  icon: ICONS.north,
  hint: (app) =>
    northState.at
      ? `Point at true north and click (5° steps; Shift = 1°). Currently ${formatAngle(northState.mouse ? northFrom(northState.at, northState.mouse, northShift) : app.store.data.settings.northAngle ?? 0)}. Esc keeps the current north.`
      : 'Click where the north arrow goes. Then point it at true north (sets the plan\'s north for sun studies).',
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
      title: 'North arrow',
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
        hintField('A plan has one north arrow; placing another moves it.'),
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
  order: 105,
  icon: ICONS.cloud,
  hint: () =>
    cloudState.pts.length
      ? 'Click more corners; double-click, Enter or click the first corner to close the cloud.'
      : 'Drag a rectangle to cloud an area, or click corners of a shape.',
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
  idleProps: () => [
    {
      title: 'New revision clouds',
      fields: [{ kind: 'length', label: 'Arc length', value: cloudSettings.arc, min: 2, max: 240, set: (v) => (cloudSettings.arc = v) }],
    },
  ],
});
