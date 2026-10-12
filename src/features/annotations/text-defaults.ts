// Default Settings > Text, Callouts and Markers (Text, Rich Text, Callouts,
// Markers, Text Styles, Notes), Note Type Management and Find/Replace Text.

import type { App } from '../../core/app';
import { newId } from '../../core/model';
import { registerCommand, registerDefaultsSection, type Field } from '../../core/registry';
import { openDefaultsSections } from '../../core/ui/defaults-dialog';
import { dimStyleOf, hintField, noteTypesOf, textStyleById, textStylesOf } from './data';
import { HEAD_OPTIONS } from './anno-entity';
import { DEFAULT_TEXT_STYLES, type Annotation, type ArrowStyle, type CalloutShape, type MarkerStyle, type NoteType, type TextDefaults, type TextStyle } from './types';

const PATH = 'Text, Callouts and Markers';

function setDefaults(app: App, fn: (t: TextDefaults) => void): void {
  app.store.commit((d) => {
    const t = { size: 6, ...(d.settings.textDefaults ?? {}) };
    fn(t);
    t.size = textStyleById({ ...d.settings, textDefaults: t }, t.style).size;
    d.settings.textDefaults = t;
  });
}

const styleOptions = (app: App): { value: string; label: string }[] => textStylesOf(app.store.data.settings).map((s) => ({ value: s.id, label: s.name }));

registerDefaultsSection({
  id: 'text',
  title: 'Text',
  order: 85,
  path: [PATH, 'Text'],
  keywords: ['text style', 'alignment', 'leader', 'arrow'],
  fields(app) {
    const t = app.store.data.settings.textDefaults ?? { size: 6 };
    const st = textStyleById(app.store.data.settings, t.style);
    return [
      { kind: 'select', label: 'Text Style', value: st.id, options: styleOptions(app), set: (v) => setDefaults(app, (x) => (x.style = v)) },
      hintField(`New text: ${st.name}, ${Math.round(st.size * 100) / 100}" characters${st.bold ? ', bold' : ''}${st.italic ? ', italic' : ''}. Edit the styles under Text Styles.`),
      {
        kind: 'select',
        label: 'Horizontal Alignment',
        value: t.align ?? 'left',
        options: [
          { value: 'left', label: 'Left' },
          { value: 'center', label: 'Center' },
          { value: 'right', label: 'Right' },
        ],
        set: (v) => setDefaults(app, (x) => (v === 'left' ? delete x.align : (x.align = v as 'center' | 'right'))),
      },
      { kind: 'select', label: 'Arrow (Leader Lines, Text Lines with Arrow)', value: t.arrow ?? 'arrow', options: HEAD_OPTIONS, set: (v) => setDefaults(app, (x) => (x.arrow = v as ArrowStyle)) },
    ];
  },
});

registerDefaultsSection({
  id: 'rich-text',
  title: 'Rich Text',
  order: 86,
  path: [PATH, 'Rich Text'],
  fields(app) {
    const t = app.store.data.settings.textDefaults ?? { size: 6 };
    return [
      { kind: 'length', label: 'Default Box Width', value: t.richWidth ?? 96, min: 6, max: 2400, set: (v) => setDefaults(app, (x) => (x.richWidth = v)) },
      hintField('Rich Text placed with a click (instead of dragging a box) gets this width. It uses the default Text Style.'),
    ];
  },
});

registerDefaultsSection({
  id: 'callouts',
  title: 'Callouts',
  order: 87,
  path: [PATH, 'Callouts'],
  dialogTitle: 'Callout Defaults',
  fields(app) {
    const t = app.store.data.settings.textDefaults ?? { size: 6 };
    return [
      {
        kind: 'select',
        label: 'Shape',
        value: t.calloutShape ?? 'circle',
        options: [
          { value: 'circle', label: 'Circle' },
          { value: 'bubble', label: 'Rounded Box' },
          { value: 'box', label: 'Box' },
          { value: 'hexagon', label: 'Hexagon' },
        ],
        set: (v) => setDefaults(app, (x) => (x.calloutShape = v as CalloutShape)),
      },
    ];
  },
});

registerDefaultsSection({
  id: 'markers',
  title: 'Markers',
  order: 88,
  path: [PATH, 'Markers'],
  dialogTitle: 'Marker Defaults',
  fields(app) {
    const t = app.store.data.settings.textDefaults ?? { size: 6 };
    return [
      {
        kind: 'select',
        label: 'Marker Type',
        value: t.markerStyle ?? 'point',
        options: [
          { value: 'point', label: 'Point Marker' },
          { value: 'boring', label: 'Test Boring' },
          { value: 'level', label: 'Level Line' },
          { value: 'target', label: 'Target' },
        ],
        set: (v) => setDefaults(app, (x) => (x.markerStyle = v as MarkerStyle)),
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Text Styles: the style being edited is remembered in preferences, so picking
// another one refreshes the dialog.

const EDIT_STYLE_PREF = 'annoEditTextStyle';

function editStyles(app: App, fn: (list: TextStyle[]) => TextStyle[] | void): void {
  app.store.commit((d) => {
    const list = textStylesOf(d.settings).map((s) => ({ ...s }));
    d.settings.textStyles = fn(list) ?? list;
  });
}

registerDefaultsSection({
  id: 'text-styles',
  title: 'Text Styles',
  order: 89,
  path: [PATH, 'Text Styles'],
  dialogTitle: 'Text Style Defaults',
  keywords: ['font', 'character height', 'bold', 'italic', 'underline'],
  fields(app) {
    const list = textStylesOf(app.store.data.settings);
    const cur = list.find((s) => s.id === app.prefs.get(EDIT_STYLE_PREF)) ?? list[0];
    const edit = (fn: (s: TextStyle) => void): void =>
      editStyles(app, (l) => {
        const s = l.find((x) => x.id === cur.id);
        if (s) fn(s);
      });
    const fields: Field[] = [
      { kind: 'select', label: 'Text Style', value: cur.id, options: list.map((s) => ({ value: s.id, label: s.name })), set: (v) => app.prefs.set(EDIT_STYLE_PREF, v) },
      { kind: 'text', label: 'Name', value: cur.name, set: (v) => v.trim() && edit((s) => (s.name = v.trim())) },
      { kind: 'length', label: 'Character Height', value: cur.size, min: 0.5, max: 240, set: (v) => edit((s) => (s.size = v)) },
      { kind: 'checkbox', label: 'Bold', value: !!cur.bold, set: (v) => edit((s) => (v ? (s.bold = true) : delete s.bold)) },
      { kind: 'checkbox', label: 'Italic', value: !!cur.italic, set: (v) => edit((s) => (v ? (s.italic = true) : delete s.italic)) },
      { kind: 'checkbox', label: 'Underline', value: !!cur.underline, set: (v) => edit((s) => (v ? (s.underline = true) : delete s.underline)) },
      { kind: 'color', label: 'Text Color', value: cur.color ?? '#22211e', set: (v) => edit((s) => (s.color = v)) },
      { kind: 'checkbox', label: 'Fill Background', value: !!cur.fill, set: (v) => edit((s) => (v ? (s.fill = s.fill || '#ffffff') : delete s.fill)) },
    ];
    if (cur.fill) fields.push({ kind: 'color', label: 'Fill Color', value: cur.fill, set: (v) => edit((s) => (s.fill = v)) });
    fields.push(
      hintField('Text that uses a style takes its formatting from it, unless the text sets its own. The Default style is used for new text, callouts and markers unless the Text defaults name another.'),
      {
        kind: 'button',
        label: 'New Text Style',
        run: () => {
          const id = newId('ts');
          editStyles(app, (l) => [...l, { ...cur, id, name: `${cur.name} copy` }]);
          app.prefs.set(EDIT_STYLE_PREF, id);
        },
      },
      {
        kind: 'button',
        label: 'Delete Text Style',
        run: () => {
          if (list.length <= 1 || cur.id === 'default') {
            app.ui.toast('The Default text style cannot be deleted.', 'info');
            return;
          }
          editStyles(app, (l) => l.filter((s) => s.id !== cur.id));
          app.store.commit((d) => {
            for (const a of d.annotations ?? []) if (a.kind === 'text' && a.style === cur.id) a.style = 'default';
            if (d.settings.textDefaults?.style === cur.id) d.settings.textDefaults.style = 'default';
          });
          app.prefs.set(EDIT_STYLE_PREF, 'default');
        },
      },
      { kind: 'button', label: 'Restore Standard Styles', run: () => editStyles(app, (l) => [...l.filter((s) => !DEFAULT_TEXT_STYLES.some((x) => x.id === s.id)), ...DEFAULT_TEXT_STYLES.map((s) => ({ ...s }))]) },
    );
    return fields;
  },
});

// ---------------------------------------------------------------------------
// Notes: Note Type Management

const EDIT_NOTE_PREF = 'annoEditNoteType';

registerDefaultsSection({
  id: 'notes',
  title: 'Notes',
  order: 90,
  path: [PATH, 'Notes'],
  dialogTitle: 'Note Defaults',
  keywords: ['note type', 'note schedule'],
  fields(app) {
    const list = noteTypesOf(app.store.data.settings);
    const cur = list.find((t) => t.id === app.prefs.get(EDIT_NOTE_PREF)) ?? list[0];
    const edit = (fn: (t: NoteType[]) => NoteType[] | void): void =>
      app.store.commit((d) => {
        const l = noteTypesOf(d.settings).map((t) => ({ ...t }));
        d.settings.noteTypes = fn(l) ?? l;
      });
    return [
      { kind: 'select', label: 'Note Type', value: cur.id, options: list.map((t) => ({ value: t.id, label: t.name })), set: (v) => app.prefs.set(EDIT_NOTE_PREF, v) },
      { kind: 'text', label: 'Name', value: cur.name, set: (v) => v.trim() && edit((l) => void l.forEach((t) => t.id === cur.id && (t.name = v.trim()))) },
      {
        kind: 'select',
        label: 'Symbol',
        value: cur.shape,
        options: [
          { value: 'hexagon', label: 'Hexagon' },
          { value: 'circle', label: 'Circle' },
          { value: 'box', label: 'Box' },
          { value: 'bubble', label: 'Rounded Box' },
        ],
        set: (v) => edit((l) => void l.forEach((t) => t.id === cur.id && (t.shape = v as CalloutShape))),
      },
      {
        kind: 'button',
        label: 'New Note Type',
        run: () => {
          const id = newId('nt');
          edit((l) => [...l, { id, name: 'New Type', shape: 'hexagon' }]);
          app.prefs.set(EDIT_NOTE_PREF, id);
        },
      },
      {
        kind: 'button',
        label: 'Delete Note Type',
        run: () => {
          if (list.length <= 1) return;
          const used = (app.store.data.annotations ?? []).some((a) => a.kind === 'note' && a.type === cur.id);
          if (used) {
            app.ui.toast('Notes of this type exist; change their type first.', 'info');
            return;
          }
          edit((l) => l.filter((t) => t.id !== cur.id));
          app.prefs.set(EDIT_NOTE_PREF, list.find((t) => t.id !== cur.id)?.id ?? '');
        },
      },
      hintField('Each note type has its own symbol; a Note Schedule can list one type or all of them.'),
    ];
  },
});

registerCommand({
  id: 'annotate.noteTypes',
  label: 'Note Type Management…',
  menu: 'Annotate/Text',
  order: 60,
  description: 'Add, rename and delete the types of notes and choose their symbols.',
  run: (app) => openDefaultsSections(app, ['notes'], { notes: 'Note Type Management' }),
});

// ---------------------------------------------------------------------------
// Find/Replace Text (Edit menu)

interface TextSlot {
  get(a: Annotation): string | undefined;
  set(a: Annotation, v: string): void;
}

const SLOTS: TextSlot[] = [
  { get: (a) => ('text' in a && typeof a.text === 'string' ? a.text : undefined), set: (a, v) => ('text' in a ? ((a as { text?: string }).text = v) : undefined) },
  { get: (a) => (a.kind === 'callout' || a.kind === 'marker' ? a.lower : undefined), set: (a, v) => (a.kind === 'callout' || a.kind === 'marker' ? (a.lower = v) : undefined) },
  { get: (a) => (a.kind === 'note-schedule' ? a.title : a.kind === 'cloud' ? a.tag : undefined), set: (a, v) => (a.kind === 'note-schedule' ? (a.title = v) : a.kind === 'cloud' ? (a.tag = v) : undefined) },
];

function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function findPattern(find: string, matchCase: boolean, whole: boolean): RegExp | null {
  if (!find) return null;
  const body = escapeRe(find);
  return new RegExp(whole ? `\\b${body}\\b` : body, matchCase ? 'g' : 'gi');
}

/** Replace text in annotations and dimension overrides; returns the number of replacements. */
export function replaceInPlan(d: import('../../core/model').PlanData, re: RegExp, repl: string, levelId: string | null): number {
  let n = 0;
  const fix = (s: string | undefined): string | undefined => {
    if (!s) return s;
    const m = s.match(re);
    if (!m) return s;
    n += m.length;
    return s.replace(re, repl);
  };
  for (const a of d.annotations ?? []) {
    if (levelId && a.levelId !== levelId && a.kind !== 'north') continue;
    for (const slot of SLOTS) {
      const v = slot.get(a);
      const nv = fix(v);
      if (nv !== v && nv !== undefined) slot.set(a, nv);
    }
  }
  for (const dim of d.dimensions ?? []) {
    if (levelId && dim.levelId !== levelId) continue;
    const o = fix(dim.textOverride);
    if (o !== dim.textOverride && o !== undefined) dim.textOverride = o;
    for (const e of dim.exts ?? []) {
      if (!e?.seg) continue;
      const l = fix(e.seg.lead);
      if (l !== undefined) e.seg.lead = l;
      const t = fix(e.seg.trail);
      if (t !== undefined) e.seg.trail = t;
    }
  }
  return n;
}

registerCommand({
  id: 'edit.findReplace',
  label: 'Find/Replace Text…',
  menu: 'Edit',
  order: 40,
  description: 'Find text in text, callouts, notes, markers and dimension labels, and replace it.',
  async run(app) {
    const st = { find: '', repl: '', matchCase: false, whole: false, all: false };
    for (;;) {
      const r = await app.ui.dialog({
        title: 'Find/Replace Text',
        width: '440px',
        sections: [
          {
            title: 'Find',
            fields: [
              { kind: 'text', label: 'Find What', value: st.find, set: (v) => (st.find = v) },
              { kind: 'text', label: 'Replace With', value: st.repl, set: (v) => (st.repl = v) },
              { kind: 'checkbox', label: 'Match Case', value: st.matchCase, set: (v) => (st.matchCase = v) },
              { kind: 'checkbox', label: 'Whole Words Only', value: st.whole, set: (v) => (st.whole = v) },
              { kind: 'checkbox', label: 'All Floors', value: st.all, set: (v) => (st.all = v) },
            ],
          },
        ],
        buttons: [
          { id: 'find', label: 'Find All' },
          { id: 'replace', label: 'Replace All', primary: true },
          { id: 'close', label: 'Close' },
        ],
      });
      if (r !== 'find' && r !== 'replace') return;
      const re = findPattern(st.find, st.matchCase, st.whole);
      if (!re) continue;
      const levelId = st.all ? null : app.levelId;
      if (r === 'find') {
        const hits = (app.store.data.annotations ?? []).filter((a) => (!levelId || a.levelId === levelId) && SLOTS.some((s) => { re.lastIndex = 0; return re.test(s.get(a) ?? ''); }));
        const refs = hits.filter((a) => a.levelId === app.levelId || a.kind === 'north').map((a) => ({ type: ({ text: 'text', callout: 'callout', marker: 'marker', note: 'note', 'note-schedule': 'note-schedule', arrow: 'arrow', north: 'north-arrow', cloud: 'revision-cloud', label: 'label' } as const)[a.kind], id: a.id }));
        app.editor.setSelection(refs);
        app.ui.toast(hits.length ? `Found ${hits.length} text object${hits.length === 1 ? '' : 's'}${refs.length < hits.length ? ` (${refs.length} on this floor selected)` : ''}.` : 'Not found.', hits.length ? 'success' : 'info');
        return;
      }
      let n = 0;
      app.store.commit((d) => (n = replaceInPlan(d, re, st.repl, levelId)));
      app.ui.toast(n ? `Replaced ${n} occurrence${n === 1 ? '' : 's'}.` : 'Not found.', n ? 'success' : 'info');
      return;
    }
  },
});

export { dimStyleOf };
