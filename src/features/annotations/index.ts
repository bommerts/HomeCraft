// Annotations, as in Chief X18's CAD menu: dimensions (Manual, End-to-End,
// Point to Point, Interior, Baseline, Running, Centerline, Angular, Tape
// Measure; Auto Exterior and Auto Room Dimensions with Auto Refresh;
// temporary dimensions you can type into), text and rich text, leader
// lines, callouts, markers, notes and note schedules, text lines with
// arrows, labels, the north pointer and revision clouds; Dimension Defaults
// and Text, Callouts and Markers defaults (text styles, note types); Find/
// Replace Text; text macros (%name%) and Text Macro Management. Layers
// dimensions, dimensions-auto, text and annotations, and a "Dimensioned
// Plan" layer set.

import { registerFeature, registerLayer, registerPrefsSection, registerToolGroup } from '../../core/registry';
import './data';
import './draw';
import './dim-entity';
import './anno-entity';
import './dim-tools';
import './anno-tools';
import './dim-defaults';
import './text-defaults';
import './macro-dialog';
import './overlay';
import { closeInlineEditors } from './inline';
import { setMacroEnv } from './macros';
import { dimPick } from './dim-entity';
import { TEMP_DIMS_PREF, tempDimsOn } from './dim-tools';

registerLayer({ id: 'dimensions', name: 'Dimensions', group: 'Annotation', order: 80 });
registerLayer({ id: 'dimensions-auto', name: 'Auto Dimensions', group: 'Annotation', order: 81 });
registerLayer({ id: 'text', name: 'Text, Callouts & Labels', group: 'Annotation', order: 86 });
registerLayer({ id: 'annotations', name: 'Arrows, North Arrow & Clouds', group: 'Annotation', order: 87 });

registerToolGroup({ id: 'dimensions', label: 'Dimensions', order: 80 });
registerToolGroup({ id: 'text', label: 'Text', order: 85 });

registerPrefsSection({
  id: 'annotations',
  title: 'Dimensions',
  order: 40,
  fields: (app) => [
    {
      kind: 'checkbox',
      label: 'Show temporary dimensions for the selected object, door, window or wall',
      value: tempDimsOn(app),
      set: (v) => app.prefs.set(TEMP_DIMS_PREF, v),
    },
    {
      kind: 'checkbox',
      label: 'Dimension Line Separation Snaps (moved lines snap to the First Line Offset and Line Separation)',
      value: app.prefs.get('dimSeparationSnaps') !== false,
      set: (v) => app.prefs.set('dimSeparationSnaps', v),
    },
  ],
});

registerFeature({
  id: 'annotations',
  init(app) {
    // Global text macros: the plan file and floor names.
    setMacroEnv({
      settings: () => app.store.data.settings,
      fileName: () => (app.filePath ? (app.filePath.split(/[\\/]/).pop() ?? '').replace(/\.[^.]+$/, '') : 'Untitled'),
      levelName: (id) => app.store.data.levels.find((l) => l.id === id)?.name,
    });
    // An open inline editor never outlives a tool change, a new plan or a floor change.
    app.editor.onToolChange(() => closeInlineEditors(true));
    app.store.onLoad(() => closeInlineEditors(false));
    // Edit Extensions mode ends when the selection changes.
    app.editor.onSelectionChange(() => {
      if (dimPick.editExt && !(app.selection.length === 1 && app.selection[0].id === dimPick.editExt)) dimPick.editExt = null;
    });
  },
});
