// Entity types and property panels for text, callouts, arrows, north
// arrows, revision clouds and labels: move, rotate, copy/paste, delete,
// handles (leader tips, arrow and cloud vertices, the north direction) and
// double-click to edit text in place.

import type { App } from '../../core/app';
import { add, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { rotateAbout } from '../cad-tools/geom';
import { annoOfKind, findAnno, hintField } from './data';
import { editingIds, labelText, northVector } from './draw';
import { openTextEditor } from './inline';
import { annoSnap } from './snapping';
import { ARROW_OPTIONS } from './dim-entity';
import { ANNO_COLOR, ENTITY_OF, TEXT_SIZES, type Annotation, type AnnotationKind, type CalloutShape, type NorthStyle } from './types';

const TITLES: Record<AnnotationKind, string> = {
  text: 'Text',
  callout: 'Callout',
  arrow: 'Arrow',
  north: 'North Arrow',
  cloud: 'Revision Cloud',
  label: 'Label',
};

const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/** Every point of an annotation (for moving and rotating). */
function mapPoints(a: Annotation, fn: (p: Vec2) => Vec2): void {
  switch (a.kind) {
    case 'text':
    case 'north':
      a.at = r3(fn(a.at));
      break;
    case 'callout':
    case 'label':
      a.at = r3(fn(a.at));
      a.tip = r3(fn(a.tip));
      break;
    case 'arrow':
    case 'cloud':
      a.pts = a.pts.map((p) => r3(fn(p)));
      break;
  }
}

/** Edit the text of a text note, callout or label in place. */
export function editAnnotationText(app: App, id: string): boolean {
  const a = findAnno(app.store.data, id);
  if (!a || (a.kind !== 'text' && a.kind !== 'callout' && a.kind !== 'label')) return false;
  const done = (): void => {
    editingIds.delete(id);
    app.editor.invalidate();
  };
  editingIds.add(id);
  app.editor.invalidate();
  openTextEditor(app, {
    at: a.at,
    size: a.size,
    text: a.kind === 'label' ? labelText(app, a) : a.text,
    align: a.kind === 'text' ? a.align ?? 'left' : 'center',
    baseline: a.kind === 'text' ? 'top' : 'middle',
    angle: a.kind === 'text' ? a.angle : undefined,
    bold: a.kind === 'label' ? false : a.bold,
    italic: a.kind === 'text' ? a.italic : false,
    color: a.color,
    commit: (text) => {
      done();
      app.store.commit((d) => {
        const x = findAnno(d, id);
        if (!x) return;
        if (x.kind === 'label') {
          // Typing the target's own name back keeps the label automatic.
          if (!text.trim()) delete x.text;
          else {
            const auto = labelText(app, { ...x, text: undefined });
            if (text === auto) delete x.text;
            else x.text = text;
          }
        } else if (x.kind === 'text' || x.kind === 'callout') {
          if (!text.trim() && x.kind === 'text') d.annotations = d.annotations?.filter((q) => q.id !== id);
          else x.text = text;
        }
      });
    },
    cancel: done,
  });
  return true;
}

function vertexHandles(id: string, pts: Vec2[]): Handle[] {
  return pts.map((p, i) => ({
    p,
    kind: 'corner' as const,
    cursor: 'crosshair',
    drag: (a: App): DragSession => ({
      move(q, e) {
        const x = findAnno(a.store.data, id);
        if (!x || (x.kind !== 'arrow' && x.kind !== 'cloud')) return;
        x.pts[i] = r3(annoSnap(a, q, { free: e.shift }).point);
      },
    }),
  }));
}

function annoEntity(kind: AnnotationKind): void {
  registerEntityType({
    id: ENTITY_OF[kind],
    title: () => TITLES[kind],
    exists: (app, id) => !!annoOfKind(app.store.data, id, kind),
    // North arrows show on every floor.
    levelOf: (app, id) => (kind === 'north' ? undefined : annoOfKind(app.store.data, id, kind)?.levelId),
    remove(d, id) {
      if (d.annotations) d.annotations = d.annotations.filter((a) => a.id !== id);
    },
    translate(d, id, delta) {
      const a = annoOfKind(d, id, kind);
      if (a) mapPoints(a, (p) => add(p, delta));
    },
    rotate(d, id, angle, about) {
      const a = annoOfKind(d, id, kind);
      if (!a) return;
      mapPoints(a, (p) => rotateAbout(p, about, angle));
      if (a.kind === 'text') {
        const t = Math.atan2(Math.sin((a.angle ?? 0) + angle), Math.cos((a.angle ?? 0) + angle));
        if (Math.abs(t) < 1e-9) delete a.angle;
        else a.angle = Math.round(t * 1e6) / 1e6;
      }
    },
    copy: (app, id) => {
      const a = annoOfKind(app.store.data, id, kind);
      return a ? clone(a) : null;
    },
    paste(d, data, levelId, delta) {
      const src = data as Annotation;
      if (!src || typeof src !== 'object' || src.kind !== kind) return null;
      const a = { ...clone(src), id: newId('an'), levelId } as Annotation;
      mapPoints(a, (p) => add(p, delta));
      (d.annotations ??= []).push(a);
      return a.id;
    },
    handles(app, id): Handle[] {
      const a = annoOfKind(app.store.data, id, kind);
      if (!a) return [];
      if (a.kind === 'arrow' || a.kind === 'cloud') return vertexHandles(id, a.pts);
      if (a.kind === 'callout') {
        return [
          {
            p: a.tip,
            kind: 'corner',
            cursor: 'crosshair',
            drag: (ap: App) => ({
              move(q, e) {
                const x = annoOfKind(ap.store.data, id, 'callout');
                if (x) x.tip = r3(annoSnap(ap, q, { free: e.shift }).point);
              },
            }),
          },
        ];
      }
      if (a.kind === 'north') {
        const north = app.store.data.settings.northAngle ?? 0;
        const tip = add(a.at, { x: northVector(north).x * a.size * 0.66, y: northVector(north).y * a.size * 0.66 });
        return [
          {
            p: tip,
            kind: 'rotate',
            cursor: 'grab',
            drag: (ap: App) => ({
              move(q, e) {
                const x = annoOfKind(ap.store.data, id, 'north');
                if (!x) return;
                let deg = (Math.atan2(q.x - x.at.x, -(q.y - x.at.y)) * 180) / Math.PI;
                deg = e.shift ? Math.round(deg / 15) * 15 : Math.round(deg);
                ap.store.data.settings.northAngle = ((deg % 360) + 360) % 360;
              },
            }),
          },
        ];
      }
      return [];
    },
    drag(app, id, start) {
      const a = annoOfKind(app.store.data, id, kind);
      // Moving a callout or label box leaves its arrow pointing at the same spot.
      if (!a || (a.kind !== 'callout' && a.kind !== 'label')) return null;
      const at0 = { ...a.at };
      return {
        move(p) {
          const x = findAnno(app.store.data, id);
          if (x && (x.kind === 'callout' || x.kind === 'label')) x.at = r3(add(at0, { x: Math.round(p.x - start.x), y: Math.round(p.y - start.y) }));
        },
      };
    },
    open(app, id) {
      if (!editAnnotationText(app, id)) app.ui.showPanel('properties');
    },
  });
}

for (const k of Object.keys(ENTITY_OF) as AnnotationKind[]) annoEntity(k);

// ---------------------------------------------------------------------------
// Properties

function edit<K extends AnnotationKind>(app: App, id: string, kind: K, fn: (x: Extract<Annotation, { kind: K }>, d: PlanData) => void): void {
  app.store.commit((d) => {
    const x = annoOfKind(d, id, kind);
    if (x) fn(x, d);
  });
}

function sizeFields(value: number, set: (v: number) => void): Field[] {
  const presets = TEXT_SIZES.map((t) => ({ value: String(t.value), label: `${t.label} (${formatLength(t.value)})` }));
  if (!TEXT_SIZES.some((t) => Math.abs(t.value - value) < 1e-6)) presets.push({ value: String(value), label: `Custom (${formatLength(value)})` });
  return [
    { kind: 'select', label: 'Size', value: String(TEXT_SIZES.find((t) => Math.abs(t.value - value) < 1e-6)?.value ?? value), options: presets, set: (v) => set(Number(v)) },
    { kind: 'length', label: 'Character height', value, min: 0.5, max: 240, set },
  ];
}

const colorField = (value: string | undefined, set: (v: string) => void): Field => ({ kind: 'color', label: 'Colour', value: value ?? ANNO_COLOR, set });

export const HEAD_OPTIONS = ARROW_OPTIONS.filter((o) => o.value !== 'tick').concat([{ value: 'tick', label: 'Tick' }]);

registerProps({
  id: 'annotations',
  type: '*',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const a = findAnno(app.store.data, ref.id);
    if (!a || ENTITY_OF[a.kind] !== ref.type) return null;
    const id = a.id;
    const del: Field = { kind: 'button', label: `Delete ${TITLES[a.kind].toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() };
    const fields: Field[] = [];
    switch (a.kind) {
      case 'text':
        fields.push(
          { kind: 'text', label: 'Text', value: a.text, multiline: true, set: (v) => edit(app, id, 'text', (x) => (x.text = v)) },
          ...sizeFields(a.size, (v) => edit(app, id, 'text', (x) => (x.size = v))),
          { kind: 'checkbox', label: 'Bold', value: !!a.bold, set: (v) => edit(app, id, 'text', (x) => (v ? (x.bold = true) : delete x.bold)) },
          { kind: 'checkbox', label: 'Italic', value: !!a.italic, set: (v) => edit(app, id, 'text', (x) => (v ? (x.italic = true) : delete x.italic)) },
          {
            kind: 'select',
            label: 'Alignment',
            value: a.align ?? 'left',
            options: [
              { value: 'left', label: 'Left' },
              { value: 'center', label: 'Center' },
              { value: 'right', label: 'Right' },
            ],
            set: (v) => edit(app, id, 'text', (x) => (x.align = v as 'left' | 'center' | 'right')),
          },
          { kind: 'angle', label: 'Rotation', value: Math.round(((a.angle ?? 0) * 180) / Math.PI * 100) / 100, set: (v) => edit(app, id, 'text', (x) => (v ? (x.angle = (v * Math.PI) / 180) : delete x.angle)) },
          colorField(a.color, (v) => edit(app, id, 'text', (x) => (x.color = v))),
          { kind: 'button', label: 'Edit text in place', run: () => editAnnotationText(app, id) },
        );
        break;
      case 'callout':
        fields.push(
          { kind: 'text', label: 'Text', value: a.text, multiline: true, set: (v) => edit(app, id, 'callout', (x) => (x.text = v)) },
          {
            kind: 'select',
            label: 'Shape',
            value: a.shape,
            options: [
              { value: 'box', label: 'Box' },
              { value: 'bubble', label: 'Rounded bubble' },
              { value: 'circle', label: 'Circle' },
              { value: 'hexagon', label: 'Hexagon' },
            ],
            set: (v) => edit(app, id, 'callout', (x) => (x.shape = v as CalloutShape)),
          },
          ...sizeFields(a.size, (v) => edit(app, id, 'callout', (x) => (x.size = v))),
          { kind: 'checkbox', label: 'Bold', value: !!a.bold, set: (v) => edit(app, id, 'callout', (x) => (v ? (x.bold = true) : delete x.bold)) },
          { kind: 'select', label: 'Leader end', value: a.arrow ?? 'arrow', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'callout', (x) => (x.arrow = v as typeof x.arrow)) },
          colorField(a.color, (v) => edit(app, id, 'callout', (x) => (x.color = v))),
        );
        break;
      case 'arrow':
        fields.push(
          { kind: 'select', label: 'Head', value: a.head, options: HEAD_OPTIONS, set: (v) => edit(app, id, 'arrow', (x) => (x.head = v as typeof x.head)) },
          { kind: 'select', label: 'Tail', value: a.tail ?? 'none', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'arrow', (x) => (v === 'none' ? delete x.tail : (x.tail = v as typeof x.head))) },
          { kind: 'checkbox', label: 'Curved', value: !!a.curved, set: (v) => edit(app, id, 'arrow', (x) => (v ? (x.curved = true) : delete x.curved)) },
          { kind: 'number', label: 'Line weight', value: a.weight ?? 1, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => edit(app, id, 'arrow', (x) => (x.weight = v)) },
          { kind: 'length', label: 'Arrowhead size', value: a.size ?? 9, min: 1, max: 96, set: (v) => edit(app, id, 'arrow', (x) => (x.size = v)) },
          colorField(a.color, (v) => edit(app, id, 'arrow', (x) => (x.color = v))),
          { kind: 'info', label: 'Points', value: String(a.pts.length) },
        );
        break;
      case 'north': {
        const north = app.store.data.settings.northAngle ?? 0;
        fields.push(
          {
            kind: 'angle',
            label: 'North direction',
            value: north,
            set: (v) =>
              app.store.commit((d) => {
                d.settings.northAngle = ((v % 360) + 360) % 360;
              }),
          },
          hintField('Degrees clockwise from the top of the plan. Drag the round handle to turn it; north is used for sun studies.'),
          {
            kind: 'select',
            label: 'Style',
            value: a.style,
            options: [
              { value: 'classic', label: 'Classic (circle)' },
              { value: 'compass', label: 'Compass rose' },
              { value: 'simple', label: 'Simple arrow' },
            ],
            set: (v) => edit(app, id, 'north', (x) => (x.style = v as NorthStyle)),
          },
          { kind: 'length', label: 'Size', value: a.size, min: 6, max: 600, set: (v) => edit(app, id, 'north', (x) => (x.size = v)) },
          colorField(a.color, (v) => edit(app, id, 'north', (x) => (x.color = v))),
        );
        break;
      }
      case 'cloud':
        fields.push(
          { kind: 'length', label: 'Arc length', value: a.arc, min: 2, max: 240, set: (v) => edit(app, id, 'cloud', (x) => (x.arc = v)) },
          { kind: 'number', label: 'Line weight', value: a.weight ?? 1.25, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => edit(app, id, 'cloud', (x) => (x.weight = v)) },
          { kind: 'text', label: 'Revision tag', value: a.tag ?? '', set: (v) => edit(app, id, 'cloud', (x) => (v.trim() ? (x.tag = v.trim()) : delete x.tag)) },
          colorField(a.color, (v) => edit(app, id, 'cloud', (x) => (x.color = v))),
        );
        break;
      case 'label': {
        const auto = labelText(app, { ...a, text: undefined });
        fields.push(
          { kind: 'info', label: 'Labels', value: auto },
          { kind: 'text', label: 'Text', value: a.text ?? '', set: (v) => edit(app, id, 'label', (x) => (v.trim() ? (x.text = v) : delete x.text)) },
          hintField('Leave the text empty to show the name (or size code) of what it labels.'),
          ...sizeFields(a.size, (v) => edit(app, id, 'label', (x) => (x.size = v))),
          { kind: 'select', label: 'Leader end', value: a.arrow ?? 'dot', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'label', (x) => (x.arrow = v as typeof x.arrow)) },
          colorField(a.color, (v) => edit(app, id, 'label', (x) => (x.color = v))),
        );
        break;
      }
    }
    fields.push(del);
    return [{ title: TITLES[a.kind], order: 0, fields }];
  },
});
