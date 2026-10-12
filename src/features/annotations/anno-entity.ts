// Entity types and specification panels for text and rich text, callouts,
// markers, notes and note schedules, arrows, north arrows, revision clouds
// and labels: move, rotate, reflect, copy/paste, delete, handles (leader
// tips and bends, arrow and cloud vertices, the north direction).
//
// Open Object (double-click, Ctrl+E) opens Chief's specification dialog:
// for text the TEXT, ATTRIBUTES, TEXT STYLE, ARROW and LAYER panels. Text
// can also be edited in place (Edit Toolbar > Edit Text in Place; Rich
// Text with its Edit Bar).

import type { App } from '../../core/app';
import { add, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { layers, registerEntityType, registerProps, type DragSession, type Field, type Handle, type PropSection } from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { formatLength } from '../../core/units';
import { reflectPoint, rotateAbout } from '../cad-tools/geom';
import { annoLayer, annoOfKind, findAnno, hintField, noteNumbers, noteTypesOf, resolvedTextStyle, textStyleById, textStylesOf } from './data';
import { editingIds, labelText, leaderAttach, northVector, textBoxOf } from './draw';
import { openTextEditor } from './inline';
import { GLOBAL_MACROS, userMacros } from './macros';
import { annoSnap } from './snapping';
import { ARROW_OPTIONS } from './arrows';
import {
  ANNO_COLOR,
  ENTITY_OF,
  LAYER_OF,
  TEXT_SIZES,
  type Annotation,
  type AnnotationKind,
  type ArrowStyle,
  type CalloutShape,
  type MarkerStyle,
  type NorthStyle,
  type TextNote,
} from './types';

export const TITLES: Record<AnnotationKind, string> = {
  text: 'Text',
  callout: 'Callout',
  marker: 'Marker',
  note: 'Note',
  'note-schedule': 'Note Schedule',
  arrow: 'Text Line with Arrow',
  north: 'North Pointer',
  cloud: 'Revision Cloud',
  label: 'Label',
};

const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/** Every point of an annotation (for moving, rotating and reflecting). */
function mapPoints(a: Annotation, fn: (p: Vec2) => Vec2): void {
  switch (a.kind) {
    case 'text':
      a.at = r3(fn(a.at));
      if (a.leaders) a.leaders = a.leaders.map((l) => ({ ...l, pts: l.pts.map((p) => r3(fn(p))) }));
      break;
    case 'north':
    case 'marker':
    case 'note-schedule':
      a.at = r3(fn(a.at));
      break;
    case 'callout':
    case 'label':
    case 'note':
      a.at = r3(fn(a.at));
      a.tip = r3(fn(a.tip));
      break;
    case 'arrow':
    case 'cloud':
      a.pts = a.pts.map((p) => r3(fn(p)));
      break;
  }
}

function titleOf(a: Annotation | undefined, kind: AnnotationKind): string {
  if (a?.kind === 'text' && a.rich) return 'Rich Text';
  if (a?.kind === 'marker') return a.style === 'boring' ? 'Test Boring' : a.style === 'level' ? 'Level Line' : a.style === 'target' ? 'Marker' : 'Point Marker';
  return TITLES[kind];
}

/** Edit the text of a text, rich text, callout, note or label in place. */
export function editAnnotationText(app: App, id: string): boolean {
  const a = findAnno(app.store.data, id);
  if (!a || (a.kind !== 'text' && a.kind !== 'callout' && a.kind !== 'label' && a.kind !== 'note')) return false;
  const s = app.store.data.settings;
  const done = (): void => {
    editingIds.delete(id);
    app.editor.invalidate();
  };
  editingIds.add(id);
  app.editor.invalidate();
  const st = a.kind === 'text' ? resolvedTextStyle(s, a) : null;
  openTextEditor(app, {
    at: a.at,
    size: st?.size ?? a.size,
    text: a.kind === 'label' ? labelText(app, a) : a.text,
    align: a.kind === 'text' ? a.align ?? 'left' : a.kind === 'note' ? 'left' : 'center',
    baseline: a.kind === 'text' ? 'top' : 'middle',
    angle: a.kind === 'text' ? a.angle : undefined,
    bold: st ? st.bold : a.kind === 'callout' ? a.bold : false,
    italic: st?.italic,
    underline: st?.underline,
    color: st?.color ?? a.color,
    width: a.kind === 'text' && a.rich ? a.width : undefined,
    bar: a.kind === 'text' && a.rich ? { styles: textStylesOf(s), style: a.style ?? s.textDefaults?.style } : undefined,
    commit: (text, fmt) => {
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
        } else if (x.kind === 'text') {
          if (!text.trim()) {
            d.annotations = d.annotations?.filter((q) => q.id !== id);
            return;
          }
          x.text = text;
          if (x.rich) {
            const style = textStyleById(d.settings, fmt.style ?? x.style);
            if (fmt.style) x.style = fmt.style;
            x.size = fmt.size;
            setOwn(x, 'bold', fmt.bold, style.bold);
            setOwn(x, 'italic', fmt.italic, style.italic);
            setOwn(x, 'underline', fmt.underline, style.underline);
            if (fmt.color && fmt.color !== (style.color ?? ANNO_COLOR)) x.color = fmt.color;
            if (fmt.align && fmt.align !== 'left') x.align = fmt.align;
            else delete x.align;
          }
        } else if (x.kind === 'callout' || x.kind === 'note') {
          x.text = text;
        }
      });
    },
    cancel: done,
  });
  return true;
}

/** Store a formatting flag on a text only where it differs from its text style. */
function setOwn(x: TextNote, key: 'bold' | 'italic' | 'underline', v: boolean | undefined, styleValue: boolean | undefined): void {
  if (!!v === !!styleValue) delete x[key];
  else x[key] = !!v;
}

function pointHandle(id: string, get: (a: Annotation) => Vec2 | undefined, set: (a: Annotation, p: Vec2) => void): Handle | null {
  return {
    p: { x: 0, y: 0 },
    kind: 'corner',
    cursor: 'crosshair',
    drag: (ap: App): DragSession => ({
      move(q, e) {
        const x = findAnno(ap.store.data, id);
        if (!x || !get(x)) return;
        set(x, r3(annoSnap(ap, q, { free: e.shift }).point));
      },
    }),
  };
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
    title: (app, id) => titleOf(annoOfKind(app.store.data, id, kind), kind),
    exists: (app, id) => !!annoOfKind(app.store.data, id, kind),
    // North arrows show on every floor.
    levelOf: (app, id) => (kind === 'north' ? undefined : annoOfKind(app.store.data, id, kind)?.levelId),
    layerOf: (app, id) => {
      const a = annoOfKind(app.store.data, id, kind);
      return a ? annoLayer(a) : LAYER_OF[kind];
    },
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
    reflect(d, id, pa, pb) {
      const a = annoOfKind(d, id, kind);
      if (a) mapPoints(a, (p) => reflectPoint(p, pa, pb));
    },
    copy: (app, id) => {
      const a = annoOfKind(app.store.data, id, kind);
      return a ? clone(a) : null;
    },
    paste(d, data, levelId, delta) {
      const src = data as Annotation;
      if (!src || typeof src !== 'object' || src.kind !== kind) return null;
      const a = { ...clone(src), id: newId('an'), levelId } as Annotation;
      if (a.kind === 'note') delete a.num;
      mapPoints(a, (p) => add(p, delta));
      (d.annotations ??= []).push(a);
      return a.id;
    },
    handles(app, id): Handle[] {
      const a = annoOfKind(app.store.data, id, kind);
      if (!a) return [];
      if (a.kind === 'arrow' || a.kind === 'cloud') return vertexHandles(id, a.pts);
      if (a.kind === 'text') {
        const hs: Handle[] = [];
        (a.leaders ?? []).forEach((l, li) =>
          l.pts.forEach((p, pi) => {
            const h = pointHandle(
              id,
              (x) => (x.kind === 'text' ? x.leaders?.[li]?.pts[pi] : undefined),
              (x, q) => {
                if (x.kind === 'text' && x.leaders?.[li]) x.leaders[li].pts[pi] = q;
              },
            );
            if (h) hs.push({ ...h, p });
          }),
        );
        if (a.rich && a.width) {
          // Rich Text: drag the right edge to change the box width.
          const b = textBoxOf(app.store.data.settings, a);
          hs.push({
            p: b.toPlan({ x: b.x1, y: (b.y0 + b.y1) / 2 }),
            kind: 'edge',
            cursor: 'ew-resize',
            drag: (ap: App, start: Vec2): DragSession => {
              const w0 = a.width ?? 0;
              const ang = a.angle ?? 0;
              const u = { x: Math.cos(ang), y: Math.sin(ang) };
              const k = (a.align ?? 'left') === 'center' ? 2 : 1;
              return {
                move(q) {
                  const x = annoOfKind(ap.store.data, id, 'text');
                  if (!x) return;
                  const dw = (sub(q, start).x * u.x + sub(q, start).y * u.y) * k;
                  x.width = Math.max(x.size * 2, Math.round(w0 + dw));
                },
              };
            },
          });
        }
        return hs;
      }
      if (a.kind === 'callout' || a.kind === 'note') {
        return [
          {
            p: a.tip,
            kind: 'corner',
            cursor: 'crosshair',
            drag: (ap: App) => ({
              move(q, e) {
                const x = findAnno(ap.store.data, id);
                if (x && (x.kind === 'callout' || x.kind === 'note')) x.tip = r3(annoSnap(ap, q, { free: e.shift }).point);
              },
            }),
          },
        ];
      }
      if (a.kind === 'north') {
        const north = app.store.data.settings.northAngle ?? 0;
        const tip = add(a.at, scale(northVector(north), a.size * 0.66));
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
      // Moving a callout, note, label or text leaves its arrows pointing at the same spot.
      if (!a || (a.kind !== 'callout' && a.kind !== 'label' && a.kind !== 'note' && !(a.kind === 'text' && a.leaders?.length))) return null;
      const at0 = { ...a.at };
      return {
        move(p) {
          const x = findAnno(app.store.data, id);
          if (x && (x.kind === 'callout' || x.kind === 'label' || x.kind === 'note' || x.kind === 'text')) x.at = r3(add(at0, { x: Math.round(p.x - start.x), y: Math.round(p.y - start.y) }));
        },
      };
    },
    open(app) {
      // The generated specification dialog (Text Specification, Callout Specification...).
      app.ui.showPanel('properties');
    },
  });
}

for (const k of Object.keys(ENTITY_OF) as AnnotationKind[]) annoEntity(k);

// ---------------------------------------------------------------------------
// Edit Toolbar: Edit Text in Place (OURS) for text, rich text, callouts, notes and labels.

registerEditTool({
  id: 'annotate.editTextInPlace',
  label: 'Edit Text in Place',
  order: 205,
  types: ['text', 'callout', 'label', 'note'],
  multi: false,
  views: ['plan'],
  description: 'Type the selected text directly on the plan (Enter finishes, Esc cancels).',
  run: (app, refs) => {
    editAnnotationText(app, refs[0].id);
  },
});

// ---------------------------------------------------------------------------
// Specification panels

function edit<K extends AnnotationKind>(app: App, id: string, kind: K, fn: (x: Extract<Annotation, { kind: K }>, d: PlanData) => void): void {
  app.store.commit((d) => {
    const x = annoOfKind(d, id, kind);
    if (x) fn(x, d);
  });
}

export function sizeFields(value: number, set: (v: number) => void, label = 'Character Height'): Field[] {
  const presets = TEXT_SIZES.map((t) => ({ value: String(t.value), label: `${t.label} (${formatLength(t.value)})` }));
  if (!TEXT_SIZES.some((t) => Math.abs(t.value - value) < 1e-6)) presets.push({ value: String(value), label: `Custom (${formatLength(value)})` });
  return [{ kind: 'length', label, value, min: 0.5, max: 240, set }];
}

const colorField = (value: string | undefined, set: (v: string) => void, label = 'Color'): Field => ({ kind: 'color', label, value: value ?? ANNO_COLOR, set });

/** The Layer panel: the object's layer (annotation layers and the one it is on). */
export function layerField(current: string, set: (v: string) => void): Field {
  const opts = layers
    .sorted()
    .filter((l) => l.group === 'Annotation' || l.id === current)
    .map((l) => ({ value: l.id, label: l.name }));
  return { kind: 'select', label: 'Layer', value: current, options: opts, set };
}

export const HEAD_OPTIONS = ARROW_OPTIONS.filter((o) => o.value !== 'tick').concat([{ value: 'tick', label: 'Tick' }]);

function layerSection(app: App, a: Annotation): PropSection {
  return {
    title: 'Layer',
    panel: 'Layer',
    order: 90,
    fields: [layerField(annoLayer(a), (v) => app.store.commit((d) => {
      const x = findAnno(d, a.id);
      if (!x) return;
      if (v === LAYER_OF[x.kind]) delete x.layer;
      else x.layer = v;
    }))],
  };
}

/**
 * Chief's Text Entry area: a large box filling the panel. Enter starts a new
 * line; Ctrl+Enter is OK. Commits when it loses focus (OK blurs it first).
 */
export function textEntryField(value: string, set: (v: string) => void, rows = 8): Field {
  return {
    kind: 'custom',
    render(el) {
      const ta = document.createElement('textarea');
      ta.className = 'fld-input anno-text-entry';
      ta.rows = rows;
      ta.value = value;
      ta.spellcheck = true;
      ta.setAttribute('aria-label', 'Text');
      ta.addEventListener('input', () => (ta.dataset.edited = '1'));
      ta.addEventListener('keydown', (e) => {
        e.stopPropagation();
        if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
          e.preventDefault();
          ta.blur();
          const ok = [...(ta.closest('.cdlg')?.querySelectorAll('button') ?? [])].find((b) => b.textContent?.trim() === 'OK');
          ok?.click();
        }
      });
      ta.addEventListener('change', () => {
        delete ta.dataset.edited;
        if (ta.value !== value) set(ta.value);
      });
      el.append(ta);
    },
  };
}

/** Chief's Insert Macro button: adds "%name%" to the end of the text. */
export function insertMacroField(app: App, insert: (name: string) => void): Field {
  const options = [
    { value: '', label: 'Insert Macro…' },
    ...userMacros(app.store.data.settings).map((m) => ({ value: m.name, label: `User Defined: ${m.name}` })),
    ...GLOBAL_MACROS.map((g) => ({ value: g.name, label: `${g.group}: ${g.label} (%${g.name}%)` })),
  ];
  return { kind: 'select', label: 'Insert Macro', value: '', options, set: (v) => v && insert(v) };
}

function textSections(app: App, a: TextNote): PropSection[] {
  const id = a.id;
  const s = app.store.data.settings;
  const st = resolvedTextStyle(s, a);
  const style = textStyleById(s, a.style);
  const sections: PropSection[] = [];
  const textFields: Field[] = [textEntryField(a.text, (v) => edit(app, id, 'text', (x) => (x.text = v)))];
  textFields.push({
    kind: 'checkbox',
    label: 'Add an Arrow',
    value: !!a.leaders?.length,
    set: (v) =>
      edit(app, id, 'text', (x) => {
        if (!v) delete x.leaders;
        else if (!x.leaders?.length) {
          const b = textBoxOf(app.store.data.settings, x);
          const side = (x.align ?? 'left') === 'left' ? -1 : 1;
          const from = b.toPlan({ x: side < 0 ? b.x0 : b.x1, y: Math.min(b.y1, b.size * 0.6) });
          x.leaders = [{ pts: [r3(add(from, { x: side * b.size * 5, y: b.size * 3 }))], head: app.store.data.settings.textDefaults?.arrow ?? 'arrow' }];
        }
      }),
  });
  textFields.push(insertMacroField(app, (name) => edit(app, id, 'text', (x) => (x.text = `${x.text}%${name}%`))));
  textFields.push(hintField(a.rich ? 'Rich Text wraps inside its box; drag the box edge or set its width on the ATTRIBUTES panel. Edit Text in Place shows the Edit Bar.' : 'Ctrl+Enter or OK finishes; Enter starts a new line.'));
  sections.push({ title: a.rich ? 'Rich Text' : 'Text', panel: 'Text', order: 0, fields: textFields });
  const attr: Field[] = [
    {
      kind: 'select',
      label: 'Horizontal Alignment',
      value: a.align ?? 'left',
      options: [
        { value: 'left', label: 'Left' },
        { value: 'center', label: 'Center' },
        { value: 'right', label: 'Right' },
      ],
      set: (v) => edit(app, id, 'text', (x) => (v === 'left' ? delete x.align : (x.align = v as 'center' | 'right'))),
    },
    { kind: 'length', label: 'X Position', value: a.at.x, set: (v) => edit(app, id, 'text', (x) => (x.at = { x: v, y: x.at.y })) },
    { kind: 'length', label: 'Y Position', value: a.at.y, set: (v) => edit(app, id, 'text', (x) => (x.at = { x: x.at.x, y: v })) },
    {
      kind: 'angle',
      label: 'Angle',
      value: Math.round((((a.angle ?? 0) * 180) / Math.PI) * 100) / 100,
      set: (v) => edit(app, id, 'text', (x) => (v ? (x.angle = (v * Math.PI) / 180) : delete x.angle)),
    },
    { kind: 'checkbox', label: 'Display Border', value: !!a.border, set: (v) => edit(app, id, 'text', (x) => (v ? (x.border = true) : delete x.border)) },
  ];
  if (a.rich) {
    attr.push(
      { kind: 'checkbox', label: 'Auto Width', value: !a.width, set: (v) => edit(app, id, 'text', (x) => (v ? delete x.width : (x.width = Math.round(textBoxOf(app.store.data.settings, x).x1 - textBoxOf(app.store.data.settings, x).x0)))) },
      ...(a.width ? [{ kind: 'length', label: 'Width', value: a.width, min: 1, set: (v: number) => edit(app, id, 'text', (x) => (x.width = v)) } as Field] : []),
    );
  }
  sections.push({ title: 'Attributes', panel: 'Attributes', order: 1, fields: attr });
  const styleOpts = textStylesOf(s).map((t) => ({ value: t.id, label: t.name }));
  const tsFields: Field[] = [
    {
      kind: 'select',
      label: 'Text Style',
      value: style.id,
      options: styleOpts,
      set: (v) =>
        edit(app, id, 'text', (x, d) => {
          const ns = textStyleById(d.settings, v);
          x.style = ns.id;
          x.size = ns.size;
          // The new style's formatting applies.
          delete x.bold;
          delete x.italic;
          delete x.underline;
          delete x.color;
          delete x.fill;
        }),
    },
    ...sizeFields(st.size, (v) => edit(app, id, 'text', (x) => (x.size = v))),
    { kind: 'checkbox', label: 'Bold', value: !!st.bold, set: (v) => edit(app, id, 'text', (x, d) => setOwn(x, 'bold', v, textStyleById(d.settings, x.style).bold)) },
    { kind: 'checkbox', label: 'Italic', value: !!st.italic, set: (v) => edit(app, id, 'text', (x, d) => setOwn(x, 'italic', v, textStyleById(d.settings, x.style).italic)) },
    { kind: 'checkbox', label: 'Underline', value: !!st.underline, set: (v) => edit(app, id, 'text', (x, d) => setOwn(x, 'underline', v, textStyleById(d.settings, x.style).underline)) },
    colorField(st.color, (v) => edit(app, id, 'text', (x) => (x.color = v)), 'Text Color'),
    {
      kind: 'checkbox',
      label: 'Fill Background',
      value: !!st.fill,
      set: (v) => edit(app, id, 'text', (x) => (v ? (x.fill = x.fill ?? '#ffffff') : style.fill ? (x.fill = '') : delete x.fill)),
    },
  ];
  if (st.fill) tsFields.push(colorField(st.fill, (v) => edit(app, id, 'text', (x) => (x.fill = v)), 'Fill Color'));
  tsFields.push({
    kind: 'button',
    label: 'Use Text Style Values',
    run: () =>
      edit(app, id, 'text', (x, d) => {
        x.size = textStyleById(d.settings, x.style).size;
        delete x.bold;
        delete x.italic;
        delete x.underline;
        delete x.color;
        delete x.fill;
      }),
  });
  sections.push({ title: 'Text Style', panel: 'Text Style', order: 2, fields: tsFields });
  if (a.leaders?.length) {
    const l0 = a.leaders[0];
    sections.push({
      title: 'Arrow',
      panel: 'Arrow',
      order: 3,
      fields: [
        { kind: 'select', label: 'Arrowhead', value: l0.head, options: HEAD_OPTIONS, set: (v) => edit(app, id, 'text', (x) => x.leaders?.forEach((l) => (l.head = v as ArrowStyle))) },
        { kind: 'checkbox', label: 'Curved', value: !!l0.curved, set: (v) => edit(app, id, 'text', (x) => x.leaders?.forEach((l) => (v ? (l.curved = true) : delete l.curved))) },
        { kind: 'info', label: 'Arrows', value: String(a.leaders.length) },
      ],
    });
  }
  sections.push(layerSection(app, a));
  return sections;
}

/** Layout pages for linked callouts (from the layout feature's data, if any). */
function layoutPages(d: PlanData): { id: string; label: string }[] {
  const sheets = (d as unknown as { layout?: { sheets?: { id: string; name?: string }[] } }).layout?.sheets ?? [];
  return sheets.map((s, i) => ({ id: s.id, label: `${i + 1}${s.name ? ` – ${s.name}` : ''}` }));
}

registerProps({
  id: 'annotations',
  type: '*',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const a = findAnno(app.store.data, ref.id);
    if (!a || ENTITY_OF[a.kind] !== ref.type) return null;
    const id = a.id;
    if (a.kind === 'text') return textSections(app, a);
    const fields: Field[] = [];
    const out: PropSection[] = [];
    switch (a.kind) {
      case 'callout': {
        const pages = layoutPages(app.store.data);
        fields.push(
          { kind: 'text', label: 'Upper Text', value: a.text, set: (v) => edit(app, id, 'callout', (x) => (x.text = v)) },
          { kind: 'text', label: 'Lower Text', value: a.lower ?? '', set: (v) => edit(app, id, 'callout', (x) => (v.trim() ? (x.lower = v) : delete x.lower)) },
          {
            kind: 'select',
            label: 'Linked Page',
            value: a.linkPage ?? '',
            options: [{ value: '', label: 'None' }, ...pages.map((p) => ({ value: p.id, label: p.label }))],
            set: (v) => edit(app, id, 'callout', (x) => (v ? (x.linkPage = v) : delete x.linkPage)),
          },
          hintField('A linked callout shows the layout page number as its lower text.'),
          {
            kind: 'select',
            label: 'Shape',
            value: a.shape,
            options: [
              { value: 'circle', label: 'Circle' },
              { value: 'bubble', label: 'Rounded Box' },
              { value: 'box', label: 'Box' },
              { value: 'hexagon', label: 'Hexagon' },
            ],
            set: (v) => edit(app, id, 'callout', (x) => (x.shape = v as CalloutShape)),
          },
          { kind: 'checkbox', label: 'Section Arrow (Hat)', value: a.hat !== undefined, set: (v) => edit(app, id, 'callout', (x) => (v ? (x.hat = x.hat ?? -Math.PI / 2) : delete x.hat)) },
        );
        if (a.hat !== undefined) {
          fields.push({
            kind: 'angle',
            label: 'Arrow Direction',
            value: Math.round(((((-a.hat * 180) / Math.PI) % 360) + 360) % 360),
            set: (v) => edit(app, id, 'callout', (x) => (x.hat = Math.round((-v * Math.PI) / 180 * 1e6) / 1e6)),
          });
        }
        out.push({ title: 'Callout', panel: 'General', order: 0, fields });
        out.push({
          title: 'Text Style',
          panel: 'Text Style',
          order: 2,
          fields: [...sizeFields(a.size, (v) => edit(app, id, 'callout', (x) => (x.size = v))), { kind: 'checkbox', label: 'Bold', value: !!a.bold, set: (v) => edit(app, id, 'callout', (x) => (v ? (x.bold = true) : delete x.bold)) }, colorField(a.color, (v) => edit(app, id, 'callout', (x) => (x.color = v)))],
        });
        out.push({ title: 'Arrow', panel: 'Arrow', order: 3, fields: [{ kind: 'select', label: 'Leader End', value: a.arrow ?? 'arrow', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'callout', (x) => (x.arrow = v as ArrowStyle)) }] });
        break;
      }
      case 'marker':
        fields.push(
          {
            kind: 'select',
            label: 'Marker Type',
            value: a.style,
            options: [
              { value: 'point', label: 'Point Marker' },
              { value: 'boring', label: 'Test Boring' },
              { value: 'level', label: 'Level Line' },
              { value: 'target', label: 'Target' },
            ],
            set: (v) => edit(app, id, 'marker', (x) => (x.style = v as MarkerStyle)),
          },
          { kind: 'text', label: 'Text', value: a.text ?? '', set: (v) => edit(app, id, 'marker', (x) => (v.trim() ? (x.text = v) : delete x.text)) },
          { kind: 'text', label: 'Lower Text', value: a.lower ?? '', set: (v) => edit(app, id, 'marker', (x) => (v.trim() ? (x.lower = v) : delete x.lower)) },
          { kind: 'length', label: 'Symbol Size', value: a.size, min: 1, max: 240, set: (v) => edit(app, id, 'marker', (x) => (x.size = v)) },
        );
        if (a.style === 'level') fields.push({ kind: 'length', label: 'Line Length', value: a.length ?? 48, min: 1, set: (v) => edit(app, id, 'marker', (x) => (x.length = v)) });
        fields.push(colorField(a.color, (v) => edit(app, id, 'marker', (x) => (x.color = v))));
        out.push({ title: 'Marker', panel: 'General', order: 0, fields });
        break;
      case 'note': {
        const num = noteNumbers(app.store.data.annotations).get(a.id) ?? 0;
        fields.push(
          textEntryField(a.text, (v) => edit(app, id, 'note', (x) => (x.text = v)), 5),
          insertMacroField(app, (name) => edit(app, id, 'note', (x) => (x.text = `${x.text}%${name}%`))),
          {
            kind: 'select',
            label: 'Note Type',
            value: a.type ?? noteTypesOf(app.store.data.settings)[0].id,
            options: noteTypesOf(app.store.data.settings).map((t) => ({ value: t.id, label: t.name })),
            set: (v) => edit(app, id, 'note', (x) => (x.type = v)),
          },
          { kind: 'checkbox', label: 'Automatic Number', value: !a.num, set: (v) => edit(app, id, 'note', (x) => (v ? delete x.num : (x.num = num))) },
          ...(a.num ? [{ kind: 'number', label: 'Number', value: a.num, min: 1, max: 9999, step: 1, set: (v: number) => edit(app, id, 'note', (x) => (x.num = Math.max(1, Math.round(v)))) } as Field] : [{ kind: 'info', label: 'Number', value: String(num) } as Field]),
          hintField('Notes are listed with their numbers in a Note Schedule (CAD > Text > Note Schedule).'),
        );
        out.push({ title: 'Note', panel: 'General', order: 0, fields });
        out.push({ title: 'Text Style', panel: 'Text Style', order: 2, fields: [...sizeFields(a.size, (v) => edit(app, id, 'note', (x) => (x.size = v))), colorField(a.color, (v) => edit(app, id, 'note', (x) => (x.color = v)))] });
        break;
      }
      case 'note-schedule':
        fields.push(
          { kind: 'text', label: 'Title', value: a.title ?? 'Notes', set: (v) => edit(app, id, 'note-schedule', (x) => (x.title = v)) },
          {
            kind: 'select',
            label: 'Note Type',
            value: a.type ?? '',
            options: [{ value: '', label: 'All Note Types' }, ...noteTypesOf(app.store.data.settings).map((t) => ({ value: t.id, label: t.name }))],
            set: (v) => edit(app, id, 'note-schedule', (x) => (v ? (x.type = v) : delete x.type)),
          },
          { kind: 'checkbox', label: 'Notes on All Floors', value: !!a.allFloors, set: (v) => edit(app, id, 'note-schedule', (x) => (v ? (x.allFloors = true) : delete x.allFloors)) },
          ...sizeFields(a.size, (v) => edit(app, id, 'note-schedule', (x) => (x.size = v))),
          colorField(a.color, (v) => edit(app, id, 'note-schedule', (x) => (x.color = v))),
        );
        out.push({ title: 'Schedule', panel: 'General', order: 0, fields });
        break;
      case 'arrow':
        out.push({
          title: 'Arrow',
          panel: 'Arrow',
          order: 0,
          fields: [
            { kind: 'select', label: 'Arrowhead (End)', value: a.head, options: HEAD_OPTIONS, set: (v) => edit(app, id, 'arrow', (x) => (x.head = v as ArrowStyle)) },
            { kind: 'select', label: 'Arrowhead (Start)', value: a.tail ?? 'none', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'arrow', (x) => (v === 'none' ? delete x.tail : (x.tail = v as ArrowStyle))) },
            { kind: 'length', label: 'Arrow Size', value: a.size ?? 9, min: 1, max: 96, set: (v) => edit(app, id, 'arrow', (x) => (x.size = v)) },
            { kind: 'checkbox', label: 'Curved', value: !!a.curved, set: (v) => edit(app, id, 'arrow', (x) => (v ? (x.curved = true) : delete x.curved)) },
            { kind: 'info', label: 'Points', value: String(a.pts.length) },
          ],
        });
        out.push({
          title: 'Line Style',
          panel: 'Line Style',
          order: 1,
          fields: [
            { kind: 'number', label: 'Line Weight', value: a.weight ?? 1, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => edit(app, id, 'arrow', (x) => (x.weight = v)) },
            colorField(a.color, (v) => edit(app, id, 'arrow', (x) => (x.color = v)), 'Line Color'),
          ],
        });
        break;
      case 'north': {
        const north = app.store.data.settings.northAngle ?? 0;
        fields.push(
          {
            kind: 'angle',
            label: 'North Direction',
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
        out.push({ title: 'North Pointer', panel: 'General', order: 0, fields });
        break;
      }
      case 'cloud':
        out.push({
          title: 'Revision Cloud',
          panel: 'General',
          order: 0,
          fields: [
            { kind: 'length', label: 'Arc Length', value: a.arc, min: 2, max: 240, set: (v) => edit(app, id, 'cloud', (x) => (x.arc = v)) },
            { kind: 'text', label: 'Revision Tag', value: a.tag ?? '', set: (v) => edit(app, id, 'cloud', (x) => (v.trim() ? (x.tag = v.trim()) : delete x.tag)) },
          ],
        });
        out.push({
          title: 'Line Style',
          panel: 'Line Style',
          order: 1,
          fields: [
            { kind: 'number', label: 'Line Weight', value: a.weight ?? 1.25, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => edit(app, id, 'cloud', (x) => (x.weight = v)) },
            colorField(a.color, (v) => edit(app, id, 'cloud', (x) => (x.color = v)), 'Line Color'),
          ],
        });
        break;
      case 'label': {
        const auto = labelText(app, { ...a, text: undefined });
        fields.push(
          { kind: 'info', label: 'Labels', value: auto },
          { kind: 'text', label: 'Text', value: a.text ?? '', set: (v) => edit(app, id, 'label', (x) => (v.trim() ? (x.text = v) : delete x.text)) },
          hintField('Leave the text empty to show the name (or size code) of what it labels.'),
          ...sizeFields(a.size, (v) => edit(app, id, 'label', (x) => (x.size = v))),
          { kind: 'select', label: 'Leader End', value: a.arrow ?? 'dot', options: HEAD_OPTIONS, set: (v) => edit(app, id, 'label', (x) => (x.arrow = v as ArrowStyle)) },
          colorField(a.color, (v) => edit(app, id, 'label', (x) => (x.color = v))),
        );
        out.push({ title: 'Label', panel: 'General', order: 0, fields });
        break;
      }
    }
    out.push(layerSection(app, a));
    // Kept for the Object Properties side window (the dialog drops Delete buttons).
    out[0].fields.push({ kind: 'button', label: `Delete ${titleOf(a, a.kind).toLowerCase()}`, danger: true, run: () => app.editor.deleteSelection() });
    return out;
  },
});

/** Leader tips of a text, for snapping its attachment (exported for tools). */
export function textLeaderAttach(app: App, t: TextNote, toward: Vec2): Vec2 {
  return leaderAttach(app.store.data.settings, t, toward);
}
